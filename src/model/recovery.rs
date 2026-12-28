//! Copias de recuperación: si el programa se cierra de golpe, lo que no se había guardado se
//! puede recuperar la próxima vez.
//!
//! Cada vez que se abre, el programa usa una carpeta propia y la deja trabada mientras está
//! abierto. Al arrancar, una carpeta que nadie tiene trabada es de uno que no llegó a
//! cerrarse bien. Si se cierra como corresponde, borra la suya.

use super::document::OpenDocument;
use super::editor::Editor;
use super::file::{Stamp, location, write_file};
use super::import::Lost;
use super::odt;
use super::page::Document;
use super::spelling::Language;
use eframe::egui::Id;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const LOCK: &str = "abierto";

/// Un documento que quedó de una vez anterior.
pub struct Found {
    pub name: String,
    /// De qué archivo era, si tenía.
    pub path: Option<PathBuf>,
    /// Cuánto hace de la última copia.
    pub age: Duration,
    stamp: Option<Stamp>,
    lost: Vec<Lost>,
    /// La copia, sin su extensión: tiene un .odt y un .json.
    copy: PathBuf,
    /// Mientras se decide qué hacer, que no lo ofrezca otro programa abierto a la vez.
    _lock: Arc<Option<File>>,
}

enum Task {
    Write(PathBuf, Box<Document>, Value),
    Remove(PathBuf),
}

/// Escribe y borra las copias en otro hilo, en orden, para no trabar la ventana.
struct Worker {
    tasks: Sender<Task>,
    thread: JoinHandle<()>,
    folder: PathBuf,
    lock: Option<File>,
}

/// Lo que se sabe de la copia de un documento.
struct Copy {
    file: PathBuf,
    /// Momento del documento que tiene guardado.
    revision: u64,
}

#[derive(Default)]
pub struct Recovery {
    /// Donde van las carpetas de cada vez. Sin ella no se guarda nada.
    base: Option<PathBuf>,
    worker: Option<Worker>,
    copies: HashMap<Id, Copy>,
    count: usize,
    failed: Arc<AtomicBool>,
}

impl Recovery {
    /// Empieza a usar una carpeta, y devuelve lo que haya quedado de otras veces.
    pub fn start(base: PathBuf) -> (Self, Vec<Found>) {
        let found = search(&base);
        let recovery = Self {
            base: Some(base),
            ..Self::default()
        };
        (recovery, found)
    }

    /// Crea la carpeta de esta vez, recién cuando hace falta.
    fn worker(&mut self) -> Option<&Worker> {
        if self.worker.is_none() {
            let since = SystemTime::now().duration_since(UNIX_EPOCH);
            let name = format!(
                "{}-{}",
                since.unwrap_or_default().as_millis(),
                std::process::id()
            );
            let folder = self.base.as_ref()?.join(name);
            fs::create_dir_all(&folder).ok()?;
            let lock = File::create(folder.join(LOCK)).ok();
            let lock = lock.filter(|l| l.try_lock().is_ok());
            let (tasks, pending) = channel();
            let failed = Arc::clone(&self.failed);
            let thread = std::thread::spawn(move || {
                for task in pending {
                    let result = match task {
                        Task::Write(copy, document, info) => write(&copy, &document, &info),
                        Task::Remove(copy) => {
                            remove(&copy);
                            Ok(())
                        }
                    };
                    failed.store(result.is_err(), Ordering::Relaxed);
                }
            });
            self.worker = Some(Worker {
                tasks,
                thread,
                folder,
                lock,
            });
        }
        self.worker.as_ref()
    }

    /// Si la copia de un documento está al día.
    pub fn is_current(&self, document: &OpenDocument) -> bool {
        let copy = self.copies.get(&document.id());
        copy.is_some_and(|c| c.revision == document.editor.revision())
            && !self.failed.load(Ordering::Relaxed)
    }

    /// Guarda una copia de un documento.
    pub fn save(&mut self, document: &OpenDocument) {
        let known = self.copies.get(&document.id()).map(|c| c.file.clone());
        self.count += 1;
        let name = self.count.to_string();
        let Some(worker) = self.worker() else {
            return;
        };
        let file = known.unwrap_or_else(|| worker.folder.join(name));
        let info = describe(document);
        let content = Box::new(document.editor.document());
        let _ = worker.tasks.send(Task::Write(file.clone(), content, info));
        let revision = document.editor.revision();
        self.copies.insert(document.id(), Copy { file, revision });
    }

    /// Borra las copias de los documentos que no están entre esos: ya se guardaron o se
    /// cerraron.
    pub fn keep_only(&mut self, documents: &[Id]) {
        let Some(worker) = &self.worker else {
            return;
        };
        self.copies.retain(|id, copy| {
            let keep = documents.contains(id);
            if !keep {
                let _ = worker.tasks.send(Task::Remove(copy.file.clone()));
            }
            keep
        });
    }

    /// Abre uno de los que quedaron. Su copia pasa a ser de este programa.
    pub fn open(&mut self, found: &Found) -> Result<OpenDocument, String> {
        let data = fs::read(found.copy.with_extension("odt"))
            .map_err(|e| format!("No se pudo leer la copia: {e}"))?;
        let mut editor = Editor::new(odt::read(&data)?.document);
        editor.mark_changed();
        let mut document = OpenDocument::new(found.name.clone(), Language::default());
        document.path = found.path.clone();
        document.stamp = found.stamp;
        document.lost.clone_from(&found.lost);
        document.editor = editor;
        self.save(&document);
        // Recién se borra la anterior cuando ya está escrita la nueva.
        if let Some(worker) = &self.worker {
            let _ = worker.tasks.send(Task::Remove(found.copy.clone()));
        }
        Ok(document)
    }

    /// El programa se cierra bien: no queda nada para recuperar.
    pub fn finish(&mut self) {
        if let Some(worker) = self.worker.take() {
            let Worker {
                tasks,
                thread,
                folder,
                lock,
            } = worker;
            drop(tasks);
            let _ = thread.join();
            drop(lock);
            let _ = fs::remove_dir_all(folder);
        }
        self.copies.clear();
        if let Some(base) = &self.base {
            clean(base);
        }
    }

    /// Espera a que estén escritas todas las copias.
    #[cfg(test)]
    pub fn wait(&mut self) {
        if let Some(worker) = self.worker.take() {
            drop(worker.tasks);
            worker.thread.join().unwrap();
        }
    }
}

/// No quiere recuperarlo.
pub fn discard(found: &Found) {
    remove(&found.copy);
}

fn describe(document: &OpenDocument) -> Value {
    let lost = document.lost.iter();
    let lost: Vec<_> = lost
        .map(|l| Lost::ALL.iter().position(|a| a == l))
        .collect();
    let modified = document.stamp.map(|(size, modified)| {
        let since = modified.duration_since(UNIX_EPOCH).unwrap_or_default();
        json!([size, since.as_secs(), since.subsec_nanos()])
    });
    json!({
        "nombre": document.name,
        "archivo": document.path.as_deref().map(location),
        "marca": modified,
        "falta": lost,
    })
}

fn write(copy: &Path, document: &Document, info: &Value) -> std::io::Result<()> {
    write_file(
        &copy.with_extension("odt"),
        &odt::write(document, info["nombre"].as_str().unwrap_or_default()),
    )?;
    write_file(&copy.with_extension("json"), info.to_string().as_bytes())
}

fn remove(copy: &Path) {
    for extension in ["odt", "json"] {
        let _ = fs::remove_file(copy.with_extension(extension));
    }
}

/// Las copias de los programas que no se cerraron bien, de la más nueva a la más vieja.
fn search(base: &Path) -> Vec<Found> {
    let mut result = Vec::new();
    let folders = fs::read_dir(base).into_iter().flatten().flatten();
    for folder in folders.map(|f| f.path()).filter(|p| p.is_dir()) {
        let lock = File::options().write(true).open(folder.join(LOCK)).ok();
        let used = lock.as_ref().map(File::try_lock);
        if matches!(used, Some(Err(TryLockError::WouldBlock))) {
            continue; // Es de otro que está abierto.
        }
        let lock = Arc::new(lock);
        let files = fs::read_dir(&folder).into_iter().flatten().flatten();
        for file in files.map(|f| f.path()) {
            if file.extension().is_some_and(|e| e == "json")
                && let Some(found) = read_info(&file, &lock)
            {
                result.push(found);
            }
        }
    }
    result.sort_by_key(|f| f.age);
    if result.is_empty() {
        clean(base);
    }
    result
}

fn read_info(file: &Path, lock: &Arc<Option<File>>) -> Option<Found> {
    let copy = file.with_extension("");
    let written = fs::metadata(copy.with_extension("odt"))
        .ok()?
        .modified()
        .ok()?;
    let info: Value = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
    let part = |i: usize| info["marca"][i].as_u64();
    let modified = part(1).zip(part(2)).and_then(|(seconds, rest)| {
        UNIX_EPOCH.checked_add(Duration::new(seconds, rest.try_into().ok()?))
    });
    let lost = info["falta"].as_array().into_iter().flatten();
    let lost = lost.filter_map(|l| Lost::ALL.get(l.as_u64()? as usize).copied());
    Some(Found {
        name: info["nombre"].as_str()?.to_owned(),
        path: info["archivo"].as_str().map(PathBuf::from),
        age: written.elapsed().unwrap_or_default(),
        stamp: part(0).zip(modified),
        lost: lost.collect(),
        copy,
        _lock: Arc::clone(lock),
    })
}

/// Borra las carpetas que quedaron sin nada para recuperar.
fn clean(base: &Path) {
    let folders = fs::read_dir(base).into_iter().flatten().flatten();
    for folder in folders.map(|f| f.path()).filter(|p| p.is_dir()) {
        let files = fs::read_dir(&folder).into_iter().flatten().flatten();
        let mut names = files.map(|f| f.file_name());
        if !names.all(|n| n == LOCK) {
            continue;
        }
        let lock = File::options().write(true).open(folder.join(LOCK)).ok();
        let used = lock.as_ref().map(File::try_lock);
        if !matches!(used, Some(Err(TryLockError::WouldBlock))) {
            // En Windows no se puede borrar mientras está abierto.
            drop(lock);
            let _ = fs::remove_file(folder.join(LOCK));
            let _ = fs::remove_dir(&folder);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("alw-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        folder
    }

    fn written(text: &str) -> OpenDocument {
        let mut document = OpenDocument::new("carta.docx".into(), Language::default());
        document.path = Some(PathBuf::from("carta.docx"));
        document.stamp = Some((12, UNIX_EPOCH + Duration::new(1_800_000_000, 123_456_700)));
        document.lost = vec![Lost::Links, Lost::Other];
        document.editor.insert(text);
        document
    }

    fn body(document: &OpenDocument) -> String {
        document.editor.body().to_plain()
    }

    #[test]
    fn recuperar_después_de_un_cierre_de_golpe() {
        let base = folder("recuperar");
        let (mut first, found) = Recovery::start(base.clone());
        assert!(found.is_empty() && !base.exists(), "no crea nada de más");
        let mut document = written("uno");
        first.save(&document);
        document.editor.insert(" dos");
        assert!(!first.is_current(&document));
        first.save(&document);
        assert!(first.is_current(&document));
        // Mientras está abierto, otro programa no lo ofrece.
        let lock = first.worker.as_mut().and_then(|w| w.lock.take());
        first.wait();
        assert!(Recovery::start(base.clone()).1.is_empty());
        // Se cierra de golpe: nadie borra la carpeta.
        drop(lock);
        drop(first);

        let (mut second, found) = Recovery::start(base.clone());
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "carta.docx");
        assert_eq!(
            found[0].path,
            Some(location(Path::new("carta.docx")).into())
        );
        // Mientras se decide, un tercero tampoco.
        assert!(Recovery::start(base.clone()).1.is_empty());
        let recovered = second.open(&found[0]).unwrap();
        assert_eq!(body(&recovered), "uno dos");
        assert_eq!(recovered.lost, document.lost);
        assert_eq!(recovered.stamp, document.stamp);
        assert!(recovered.is_modified() && !recovered.is_untouched());
        drop(found);
        // Si se vuelve a cerrar de golpe, sigue estando, una sola vez.
        second.wait();
        drop(second);
        let (mut third, found) = Recovery::start(base.clone());
        assert_eq!(found.len(), 1);
        found.iter().for_each(discard);
        drop(found);
        // Al cerrarlo bien no queda nada.
        third.save(&written("tres"));
        third.finish();
        assert_eq!(fs::read_dir(&base).unwrap().count(), 0);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn borrar_las_que_no_hacen_falta() {
        let base = folder("borrar");
        let (mut recovery, _) = Recovery::start(base.clone());
        let documents = [written("a"), written("b")];
        documents.iter().for_each(|d| recovery.save(d));
        recovery.keep_only(&[documents[1].id()]);
        recovery.wait();
        drop(recovery);
        let found = Recovery::start(base.clone()).1;
        assert_eq!(found.len(), 1);
        drop(found);
        fs::remove_dir_all(base).unwrap();
    }
}

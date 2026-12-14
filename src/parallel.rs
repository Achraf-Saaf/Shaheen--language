// ═══════════════════════════════════════════════════════════════════════
// Shahin Parallel Compilation
// Compiles multiple files in parallel using thread pool
// ═══════════════════════════════════════════════════════════════════════

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

// ═══════════════════════════════════════════════════════════════════════
// Compilation Task
// ═══════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone)]
pub struct CompilationTask {
    pub id: usize,
    pub source_path: PathBuf,
    pub output_path: PathBuf,
    pub dependencies: Vec<PathBuf>,
}

impl CompilationTask {
    pub fn new(id: usize, source_path: PathBuf, output_path: PathBuf) -> Self {
        Self {
            id,
            source_path,
            output_path,
            dependencies: Vec::new(),
        }
    }

    pub fn with_dependencies(mut self, dependencies: Vec<PathBuf>) -> Self {
        self.dependencies = dependencies;
        self
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Compilation Result
// ═══════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone)]
pub struct CompilationResult {
    pub task_id: usize,
    pub success: bool,
    pub duration_ms: u64,
    pub output_size: usize,
    pub errors: Vec<String>,
}

impl CompilationResult {
    pub fn success(task_id: usize, duration_ms: u64, output_size: usize) -> Self {
        Self {
            task_id,
            success: true,
            duration_ms,
            output_size,
            errors: Vec::new(),
        }
    }

    pub fn failure(task_id: usize, duration_ms: u64, errors: Vec<String>) -> Self {
        Self {
            task_id,
            success: false,
            duration_ms,
            output_size: 0,
            errors,
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Thread Pool
// ═══════════════════════════════════════════════════════════════════════

pub struct ThreadPool {
    workers: Vec<Worker>,
    sender: crossbeam_channel::Sender<Message>,
}

type Job = Box<dyn FnOnce() + Send + 'static>;

enum Message {
    NewJob(Job),
    Terminate,
}

impl ThreadPool {
    pub fn new(size: usize) -> Self {
        assert!(size > 0);
        let (sender, receiver) = crossbeam_channel::unbounded();

        let mut workers = Vec::with_capacity(size);

        for _ in 0..size {
            workers.push(Worker::new(receiver.clone()));
        }

        Self { workers, sender }
    }

    pub fn execute<F>(&self, f: F)
    where
        F: FnOnce() + Send + 'static,
    {
        let job = Box::new(f);
        self.sender.send(Message::NewJob(job)).unwrap();
    }

    pub fn size(&self) -> usize {
        self.workers.len()
    }
}

impl Drop for ThreadPool {
    fn drop(&mut self) {
        for _ in &self.workers {
            self.sender.send(Message::Terminate).unwrap();
        }

        for worker in &mut self.workers {
            if let Some(thread) = worker.thread.take() {
                thread.join().unwrap();
            }
        }
    }
}

struct Worker {
    thread: Option<thread::JoinHandle<()>>,
}

impl Worker {
    fn new(receiver: crossbeam_channel::Receiver<Message>) -> Self {
        let thread = thread::spawn(move || loop {
            let message = receiver.recv().unwrap();

            match message {
                Message::NewJob(job) => {
                    job();
                }
                Message::Terminate => {
                    break;
                }
            }
        });

        Self {
            thread: Some(thread),
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Parallel Compiler
// ═══════════════════════════════════════════════════════════════════════

pub struct ParallelCompiler {
    thread_pool: ThreadPool,
    results: Arc<Mutex<HashMap<usize, CompilationResult>>>,
}

impl ParallelCompiler {
    pub fn new(num_threads: usize) -> Self {
        let num_threads = num_threads.max(1).min(num_cpus::get());
        let thread_pool = ThreadPool::new(num_threads);

        Self {
            thread_pool,
            results: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn with_default_threads() -> Self {
        Self::new(num_cpus::get())
    }

    pub fn compile_task(&self, task: CompilationTask) {
        let results = Arc::clone(&self.results);

        self.thread_pool.execute(move || {
            let start = Instant::now();

            // In a real implementation, this would actually compile the file
            // For now, we simulate compilation
            let success = simulate_compilation(&task.source_path, &task.output_path);
            let duration_ms = start.elapsed().as_millis() as u64;

            let result = if success {
                let output_size = std::fs::metadata(&task.output_path)
                    .map(|m| m.len() as usize)
                    .unwrap_or(0);
                CompilationResult::success(task.id, duration_ms, output_size)
            } else {
                CompilationResult::failure(
                    task.id,
                    duration_ms,
                    vec!["Compilation error".to_string()],
                )
            };

            results.lock().unwrap().insert(task.id, result);
        });
    }

    pub fn compile_tasks(&self, tasks: Vec<CompilationTask>) {
        for task in tasks {
            self.compile_task(task);
        }
    }

    pub fn compile_tasks_with_dependencies(&self, tasks: Vec<CompilationTask>) {
        // Sort tasks by dependencies (topological sort)
        let sorted = self.topological_sort(tasks);

        for task in sorted {
            self.compile_task(task);
        }
    }

    pub fn wait_for_completion(&self) -> Vec<CompilationResult> {
        // In a real implementation, this would wait for all tasks to complete
        // For now, we just return the current results
        let results = self.results.lock().unwrap();
        results.values().cloned().collect()
    }

    pub fn get_result(&self, task_id: usize) -> Option<CompilationResult> {
        let results = self.results.lock().unwrap();
        results.get(&task_id).cloned()
    }

    pub fn clear_results(&self) {
        self.results.lock().unwrap().clear();
    }

    pub fn thread_count(&self) -> usize {
        self.thread_pool.size()
    }

    fn topological_sort(&self, tasks: Vec<CompilationTask>) -> Vec<CompilationTask> {
        let mut task_map: HashMap<PathBuf, CompilationTask> = HashMap::new();
        let mut in_degree: HashMap<PathBuf, usize> = HashMap::new();
        let mut adj_list: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();

        for task in &tasks {
            task_map.insert(task.source_path.clone(), task.clone());
            in_degree.insert(task.source_path.clone(), 0);
        }

        for task in &tasks {
            for dep in &task.dependencies {
                adj_list
                    .entry(dep.clone())
                    .or_insert_with(Vec::new)
                    .push(task.source_path.clone());
                *in_degree.entry(task.source_path.clone()).or_insert(0) += 1;
            }
        }

        let mut queue: Vec<PathBuf> = in_degree
            .iter()
            .filter(|(_, &deg)| deg == 0)
            .map(|(path, _)| path.clone())
            .collect();

        let mut sorted = Vec::new();

        while let Some(current) = queue.pop() {
            if let Some(task) = task_map.remove(&current) {
                sorted.push(task);
            }

            if let Some(neighbors) = adj_list.get(&current) {
                for neighbor in neighbors {
                    if let Some(deg) = in_degree.get_mut(neighbor) {
                        *deg -= 1;
                        if *deg == 0 {
                            queue.push(neighbor.clone());
                        }
                    }
                }
            }
        }

        sorted
    }
}

impl Default for ParallelCompiler {
    fn default() -> Self {
        Self::with_default_threads()
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Compilation Statistics
// ═══════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone)]
pub struct CompilationStats {
    pub total_tasks: usize,
    pub successful: usize,
    pub failed: usize,
    pub total_duration_ms: u64,
    pub average_duration_ms: f64,
    pub total_output_size: usize,
}

impl CompilationStats {
    pub fn from_results(results: &[CompilationResult]) -> Self {
        let total_tasks = results.len();
        let successful = results.iter().filter(|r| r.success).count();
        let failed = total_tasks - successful;
        let total_duration_ms: u64 = results.iter().map(|r| r.duration_ms).sum();
        let average_duration_ms = if total_tasks > 0 {
            total_duration_ms as f64 / total_tasks as f64
        } else {
            0.0
        };
        let total_output_size: usize = results.iter().map(|r| r.output_size).sum();

        Self {
            total_tasks,
            successful,
            failed,
            total_duration_ms,
            average_duration_ms,
            total_output_size,
        }
    }

    pub fn print(&self) {
        println!("═══════════════════════════════════════════════════════════");
        println!("                    Compilation Statistics");
        println!("═══════════════════════════════════════════════════════════");
        println!();
        println!("  Total Tasks:      {}", self.total_tasks);
        println!("  Successful:       {}", self.successful);
        println!("  Failed:           {}", self.failed);
        println!();
        println!("  Total Duration:   {} ms", self.total_duration_ms);
        println!("  Average Duration: {:.2} ms", self.average_duration_ms);
        println!();
        println!("  Total Output:     {} bytes", self.total_output_size);
        println!("═══════════════════════════════════════════════════════════");
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Helper Functions
// ═══════════════════════════════════════════════════════════════════════

fn simulate_compilation(source: &Path, output: &Path) -> bool {
    // Simulate compilation by copying the file
    std::fs::copy(source, output).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_thread_pool() {
        let pool = ThreadPool::new(4);
        assert_eq!(pool.size(), 4);
    }

    #[test]
    fn test_parallel_compiler() {
        let compiler = ParallelCompiler::new(2);
        assert!(compiler.thread_count() >= 1);
    }

    #[test]
    fn test_compilation_task() {
        let task = CompilationTask::new(0, PathBuf::from("test.sha"), PathBuf::from("test.o"));
        assert_eq!(task.id, 0);
    }

    #[test]
    fn test_compilation_stats() {
        let results = vec![
            CompilationResult::success(0, 100, 1024),
            CompilationResult::success(1, 200, 2048),
            CompilationResult::failure(2, 50, vec!["error".to_string()]),
        ];

        let stats = CompilationStats::from_results(&results);
        assert_eq!(stats.total_tasks, 3);
        assert_eq!(stats.successful, 2);
        assert_eq!(stats.failed, 1);
    }

    #[test]
    fn test_topological_sort() {
        let task1 = CompilationTask::new(0, PathBuf::from("a.sha"), PathBuf::from("a.o"));
        let task2 = CompilationTask::new(1, PathBuf::from("b.sha"), PathBuf::from("b.o"))
            .with_dependencies(vec![PathBuf::from("a.sha")]);
        let task3 = CompilationTask::new(2, PathBuf::from("c.sha"), PathBuf::from("c.o"))
            .with_dependencies(vec![PathBuf::from("b.sha")]);

        let compiler = ParallelCompiler::new(2);
        let sorted = compiler.topological_sort(vec![task3, task2, task1]);

        assert_eq!(sorted[0].source_path, PathBuf::from("a.sha"));
        assert_eq!(sorted[1].source_path, PathBuf::from("b.sha"));
        assert_eq!(sorted[2].source_path, PathBuf::from("c.sha"));
    }
}

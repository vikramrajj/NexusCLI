use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "nexus",
    version,
    about = "High-performance async file explorer with code graph intelligence"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Launch interactive TUI mode (default)
    Explore,
    /// Search for files matching a pattern
    Search {
        /// Pattern to match against file names
        pattern: String,
        /// Root directory to search from (defaults to cwd)
        #[arg(short = 'd', long)]
        directory: Option<PathBuf>,
        /// Include hidden files
        #[arg(short = 'a', long)]
        all: bool,
    },
    /// Show file metadata
    Inspect {
        /// Path to the file or directory
        path: PathBuf,
    },
    /// Index the current project into the code graph
    Index {
        /// Root directory to index (defaults to cwd)
        #[arg(short = 'd', long)]
        directory: Option<PathBuf>,
        /// Force re-index even if data exists
        #[arg(short = 'f', long)]
        force: bool,
    },
    /// Query the code graph
    Graph {
        #[command(subcommand)]
        query: GraphQuery,
    },
    /// Show frecency hot files
    Hot {
        /// Maximum number of entries to show
        #[arg(short = 'n', long, default_value = "10")]
        limit: usize,
    },
    /// Cross-session memory (Memory Lens)
    Memory {
        #[command(subcommand)]
        action: MemoryAction,
    },
    /// Ask the Nexus agent (requires NEXUS_API_KEY)
    Ask {
        /// Question to ask
        question: String,
        /// Project root for tools (defaults to cwd)
        #[arg(short = 'd', long)]
        directory: Option<PathBuf>,
        /// Show tool traces
        #[arg(long)]
        verbose: bool,
    },
}

#[derive(Subcommand)]
enum GraphQuery {
    /// Full-text search across all symbols
    Search {
        /// FTS5 search query
        query: String,
        #[arg(short = 'd', long)]
        directory: Option<PathBuf>,
    },
    /// Find all callers of a symbol
    Callers {
        /// Symbol name to find callers of
        name: String,
        #[arg(short = 'd', long)]
        directory: Option<PathBuf>,
    },
    /// Find all callees of a symbol
    Callees {
        /// Symbol name to find callees of
        name: String,
        #[arg(short = 'd', long)]
        directory: Option<PathBuf>,
    },
    /// Impact analysis: what would break if this symbol changes
    Impact {
        /// Symbol name to analyze
        name: String,
        /// Maximum traversal depth
        #[arg(short = 'd', long, default_value = "5")]
        depth: usize,
        #[arg(long)]
        directory: Option<PathBuf>,
    },
    /// List all symbols in a file
    File {
        /// File path (relative to project root)
        path: PathBuf,
        #[arg(short = 'd', long)]
        directory: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum MemoryAction {
    /// Add a memory entry
    Add {
        /// Content to remember
        content: String,
        /// Kind: fact, decision, gotcha, pattern, note
        #[arg(long, default_value = "note")]
        kind: String,
        /// Optional tags (comma-separated)
        #[arg(long, default_value = "")]
        tags: String,
    },
    /// List all memories
    List {
        #[arg(long)]
        json: bool,
    },
    /// Search memories
    Search {
        query: String,
        #[arg(long)]
        kind: Option<String>,
    },
    /// Forget a memory by id
    Forget {
        id: String,
    },
}

fn project_root(directory: Option<PathBuf>) -> PathBuf {
    directory.unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

fn open_code_store(root: &std::path::Path) -> Result<nexus_core::codegen::store::CodeStore> {
    let db_path = nexus_core::paths::codegraph_db_path(root);
    let store = nexus_core::codegen::store::CodeStore::open(&db_path)
        .map_err(|e| anyhow::anyhow!("{}", e))?;
    Ok(store)
}

fn find_symbol_by_name(
    store: &nexus_core::codegen::store::CodeStore,
    name: &str,
) -> Result<Option<nexus_core::codegen::graph::Symbol>> {
    let symbols = store.load_symbols().map_err(|e| anyhow::anyhow!("{}", e))?;
    let exact = symbols.iter().find(|s| s.name == name);
    if let Some(s) = exact {
        return Ok(Some(s.clone()));
    }
    let partial = symbols.iter().find(|s| s.name.contains(name));
    Ok(partial.cloned())
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command.unwrap_or(Command::Explore) {
        Command::Explore => {
            let mut app = nexus_core::ui::App::new()?;
            app.reload().await?;

            let mut stdout = std::io::stdout();
            crossterm::execute!(stdout, crossterm::terminal::EnterAlternateScreen)?;
            crossterm::terminal::enable_raw_mode()?;

            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(stdout))?;

            let result = nexus_core::ui::run_tui(&mut app, &mut terminal).await;

            crossterm::terminal::disable_raw_mode()?;
            crossterm::execute!(
                terminal.backend_mut(),
                crossterm::terminal::LeaveAlternateScreen
            )?;

            result?;
        }
        Command::Search {
            pattern,
            directory,
            all,
        } => {
            let root = project_root(directory);
            let config = nexus_core::engine::walker::WalkConfig {
                include_hidden: all,
                ..Default::default()
            };
            let walker = nexus_core::engine::walker::FileWalker::new(&root).with_config(config);
            let results = walker.search(&pattern).await?;

            for entry in &results {
                println!("{}", entry.relative_path.display());
            }
            eprintln!("{} results", results.len());
        }
        Command::Inspect { path } => {
            let walker = nexus_core::engine::walker::FileWalker::new(".");
            let meta = walker.inspect(&path).await?;

            let file_type = if meta.is_dir {
                "directory"
            } else if meta.is_symlink {
                "symlink"
            } else {
                "file"
            };

            println!("  Path: {}", path.display());
            println!("  Type: {}", file_type);
            println!("  Size: {} bytes", meta.size);
            println!("  Mode: {:o}", meta.mode & 0o777);
            println!("  Modified: {:?}", meta.modified);
        }
        Command::Index { directory, force } => {
            let root = project_root(directory);
            let store = open_code_store(&root)?;

            if force {
                println!("Force re-indexing {}…", root.display());
            } else {
                println!("Indexing {}…", root.display());
            }

            let indexer = nexus_core::codegen::indexer::Indexer::new(root.clone());
            indexer
                .index(&store)
                .map_err(|e| anyhow::anyhow!("{}", e))?;

            let symbols = store
                .load_symbols()
                .map_err(|e| anyhow::anyhow!("{}", e))?;
            let edges = store.load_edges().map_err(|e| anyhow::anyhow!("{}", e))?;
            println!(
                "Indexed {} symbols, {} edges from {} (db: {})",
                symbols.len(),
                edges.len(),
                root.display(),
                nexus_core::paths::codegraph_db_path(&root).display()
            );
        }
        Command::Graph { query } => {
            handle_graph_query(query)?;
        }
        Command::Hot { limit } => {
            let scores_path = nexus_core::paths::scores_path();
            let ranking = nexus_core::engine::ranking::RankingEngine::load(&scores_path)
                .unwrap_or_else(|_| nexus_core::engine::ranking::RankingEngine::new(200));

            let hot = ranking.hot_files(limit);
            if hot.is_empty() {
                println!("No hot files yet. Navigate files in the TUI to build frecency.");
            } else {
                println!("{:<6} {:<8} PATH", "SCORE", "ACCESSES");
                for entry in hot {
                    println!(
                        "{:<6.2} {:<8} {}",
                        entry.score,
                        entry.frequency,
                        entry.path.display()
                    );
                }
            }
        }
        Command::Memory { action } => {
            handle_memory(action)?;
        }
        Command::Ask {
            question,
            directory,
            verbose,
        } => {
            handle_ask(&question, directory, verbose)?;
        }
    }

    Ok(())
}

fn handle_graph_query(query: GraphQuery) -> Result<()> {
    let (directory, run) = match &query {
        GraphQuery::Search { directory, .. } => (directory.clone(), "search"),
        GraphQuery::Callers { directory, .. } => (directory.clone(), "callers"),
        GraphQuery::Callees { directory, .. } => (directory.clone(), "callees"),
        GraphQuery::Impact { directory, .. } => (directory.clone(), "impact"),
        GraphQuery::File { directory, .. } => (directory.clone(), "file"),
    };
    let _ = run;
    let root = project_root(directory);
    let store = open_code_store(&root)?;

    match query {
        GraphQuery::Search { query, .. } => {
            let results = store.search(&query).map_err(|e| anyhow::anyhow!("{}", e))?;
            if results.is_empty() {
                println!("No symbols matching '{}'", query);
            } else {
                println!("{:<40} {:<10} {:<10} LINE", "NAME", "KIND", "FILE");
                for sym in &results {
                    let file = sym
                        .file_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("?");
                    println!(
                        "{:<40} {:<10} {:<10} {}:{}",
                        sym.name,
                        format!("{:?}", sym.kind).to_lowercase(),
                        file,
                        sym.file_path.display(),
                        sym.line_start + 1,
                    );
                }
                println!("\n{} symbols", results.len());
            }
        }
        GraphQuery::Callers { name, .. } => {
            let sym = find_symbol_by_name(&store, &name)?
                .ok_or_else(|| anyhow::anyhow!("symbol '{}' not found", name))?;
            let id = sym
                .id
                .ok_or_else(|| anyhow::anyhow!("symbol has no ID"))?;
            let callers = store.callers(id).map_err(|e| anyhow::anyhow!("{}", e))?;

            println!("Callers of {} ({}):", sym.name, callers.len());
            for (_, caller) in &callers {
                let file = caller
                    .file_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("?");
                println!(
                    "  {} {:?} — {}:{}",
                    caller.name,
                    caller.kind,
                    file,
                    caller.line_start + 1
                );
            }
            if callers.is_empty() {
                println!("  (no callers)");
            }
        }
        GraphQuery::Callees { name, .. } => {
            let sym = find_symbol_by_name(&store, &name)?
                .ok_or_else(|| anyhow::anyhow!("symbol '{}' not found", name))?;
            let id = sym
                .id
                .ok_or_else(|| anyhow::anyhow!("symbol has no ID"))?;
            let callees = store.callees(id).map_err(|e| anyhow::anyhow!("{}", e))?;

            println!("Callees of {} ({}):", sym.name, callees.len());
            for (_, callee) in &callees {
                let file = callee
                    .file_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("?");
                println!(
                    "  {} {:?} — {}:{}",
                    callee.name,
                    callee.kind,
                    file,
                    callee.line_start + 1
                );
            }
            if callees.is_empty() {
                println!("  (no callees)");
            }
        }
        GraphQuery::Impact { name, depth, .. } => {
            let sym = find_symbol_by_name(&store, &name)?
                .ok_or_else(|| anyhow::anyhow!("symbol '{}' not found", name))?;
            let id = sym
                .id
                .ok_or_else(|| anyhow::anyhow!("symbol has no ID"))?;

            let impacted = nexus_core::codegen::query::impact(&store, id, depth)
                .map_err(|e| anyhow::anyhow!("{}", e))?;

            println!("Impact analysis for {} (depth {}):", sym.name, depth);
            if impacted.is_empty() {
                println!("  No symbols would be affected.");
            } else {
                for (sym, level) in &impacted {
                    let file = sym
                        .file_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("?");
                    let indent = "  ".repeat(*level as usize);
                    println!(
                        "{}{} {:?} — {}:{}",
                        indent,
                        sym.name,
                        sym.kind,
                        file,
                        sym.line_start + 1
                    );
                }
                println!("\n{} symbols affected", impacted.len());
            }
        }
        GraphQuery::File { path, .. } => {
            let symbols = store
                .get_symbols_by_file(&path)
                .map_err(|e| anyhow::anyhow!("{}", e))?;
            if symbols.is_empty() {
                println!("No symbols found in {}", path.display());
            } else {
                println!("Symbols in {} ({}):", path.display(), symbols.len());
                for sym in &symbols {
                    println!(
                        "  {:<10} {:<40} {}:{}",
                        format!("{:?}", sym.kind).to_lowercase(),
                        sym.name,
                        sym.line_start + 1,
                        sym.col_start + 1,
                    );
                }
            }
        }
    }

    Ok(())
}

fn handle_memory(action: MemoryAction) -> Result<()> {
    use nexus_core::memory::store::{MemoryKind, MemoryStore};
    use nexus_core::memory::search::search_entries;

    let mut store = MemoryStore::open_default().map_err(|e| anyhow::anyhow!("{}", e))?;

    match action {
        MemoryAction::Add {
            content,
            kind,
            tags,
        } => {
            let kind = MemoryKind::parse(&kind)
                .ok_or_else(|| anyhow::anyhow!("invalid kind '{}'; use fact|decision|gotcha|pattern|note", kind))?;
            let tags: Vec<String> = tags
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            let entry = store
                .add(kind, content, tags)
                .map_err(|e| anyhow::anyhow!("{}", e))?;
            println!("[{}] ({}) {}", entry.id, entry.kind.as_str(), entry.content);
        }
        MemoryAction::List { json } => {
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(store.list())
                        .map_err(|e| anyhow::anyhow!("{}", e))?
                );
            } else if store.list().is_empty() {
                println!("No memories yet. Use: nexus memory add \"...\"");
            } else {
                for e in store.list() {
                    let tag_s = if e.tags.is_empty() {
                        String::new()
                    } else {
                        format!(" #{}", e.tags.join(","))
                    };
                    println!(
                        "[{}] ({}) {}{}",
                        e.id,
                        e.kind.as_str(),
                        e.content,
                        tag_s
                    );
                }
            }
        }
        MemoryAction::Search { query, kind } => {
            let kind = match kind {
                Some(k) => Some(
                    MemoryKind::parse(&k)
                        .ok_or_else(|| anyhow::anyhow!("invalid kind '{}'", k))?,
                ),
                None => None,
            };
            let hits = search_entries(store.list(), &query, kind.as_ref());
            if hits.is_empty() {
                println!("No memories matching '{}'", query);
            } else {
                for e in hits {
                    println!("[{}] ({}) {}", e.id, e.kind.as_str(), e.content);
                }
            }
        }
        MemoryAction::Forget { id } => {
            let removed = store.forget(&id).map_err(|e| anyhow::anyhow!("{}", e))?;
            if removed {
                println!("Forgot {}", id);
            } else {
                println!("No memory with id {}", id);
            }
        }
    }
    Ok(())
}

fn handle_ask(question: &str, directory: Option<PathBuf>, verbose: bool) -> Result<()> {
    use nexus_core::agent::provider::{OpenAiCompat, ProviderConfig};
    use nexus_core::agent::session::AgentSession;
    use nexus_core::memory::store::MemoryStore;

    let root = project_root(directory);
    let store = open_code_store(&root).ok();
    let memory = MemoryStore::open_default().ok();

    let config = ProviderConfig::from_env().map_err(|e| anyhow::anyhow!("{}", e))?;
    let provider = OpenAiCompat::new(config).map_err(|e| anyhow::anyhow!("{}", e))?;

    let session = AgentSession {
        provider: &provider,
        project_root: &root,
        store: store.as_ref(),
        memory: memory.as_ref(),
        max_tool_rounds: 3,
    };

    let reply = session.run(question).map_err(|e| anyhow::anyhow!("{}", e))?;
    if verbose {
        for t in &reply.tool_traces {
            eprintln!("{}", t);
        }
    }
    println!("{}", reply.text);
    Ok(())
}

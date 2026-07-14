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
    /// Search for files matching a pattern (frecency-ranked when scores exist)
    Search {
        /// Pattern to match against file names
        pattern: String,
        /// Root directory to search from (defaults to cwd)
        #[arg(short = 'd', long)]
        directory: Option<PathBuf>,
        /// Include hidden files
        #[arg(short = 'a', long)]
        all: bool,
        /// Disable frecency ranking
        #[arg(long)]
        no_rank: bool,
    },
    /// Show file metadata
    Inspect {
        path: PathBuf,
    },
    /// Index the current project into the code graph
    Index {
        #[arg(short = 'd', long)]
        directory: Option<PathBuf>,
        /// Force full re-index even if fingerprints match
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
        #[arg(short = 'n', long, default_value = "10")]
        limit: usize,
    },
    /// Cross-session memory (Memory Lens)
    Memory {
        #[command(subcommand)]
        action: MemoryAction,
    },
    /// Ask the Nexus agent (use --offline without API key)
    Ask {
        question: String,
        #[arg(short = 'd', long)]
        directory: Option<PathBuf>,
        #[arg(long)]
        verbose: bool,
        /// Tool-only mode: no LLM / no NEXUS_API_KEY required
        #[arg(long)]
        offline: bool,
    },
    /// Run MCP-compatible JSON-RPC server on stdio
    Mcp {
        #[arg(short = 'd', long)]
        directory: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum GraphQuery {
    Search {
        query: String,
        #[arg(short = 'd', long)]
        directory: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    Callers {
        name: String,
        #[arg(short = 'd', long)]
        directory: Option<PathBuf>,
    },
    Callees {
        name: String,
        #[arg(short = 'd', long)]
        directory: Option<PathBuf>,
    },
    Impact {
        name: String,
        #[arg(short = 'd', long, default_value = "5")]
        depth: usize,
        #[arg(long)]
        directory: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    File {
        path: PathBuf,
        #[arg(short = 'd', long)]
        directory: Option<PathBuf>,
    },
    /// Export graph query results as JSON (search | explore | impact | pack)
    Export {
        /// Export kind: search, explore, impact, pack
        #[arg(long, default_value = "pack")]
        kind: String,
        /// Search query or symbol name
        query: String,
        #[arg(long, default_value = "5")]
        depth: usize,
        #[arg(short = 'd', long)]
        directory: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum MemoryAction {
    Add {
        content: String,
        #[arg(long, default_value = "note")]
        kind: String,
        #[arg(long, default_value = "")]
        tags: String,
        /// Project root for project-scoped memory
        #[arg(short = 'd', long)]
        directory: Option<PathBuf>,
        /// Force global ~/.nexus/memory (ignore project)
        #[arg(long)]
        global: bool,
    },
    List {
        #[arg(long)]
        json: bool,
        #[arg(short = 'd', long)]
        directory: Option<PathBuf>,
        #[arg(long)]
        global: bool,
    },
    Search {
        query: String,
        #[arg(long)]
        kind: Option<String>,
        #[arg(short = 'd', long)]
        directory: Option<PathBuf>,
        #[arg(long)]
        global: bool,
    },
    Forget {
        id: String,
        #[arg(short = 'd', long)]
        directory: Option<PathBuf>,
        #[arg(long)]
        global: bool,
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
    nexus_core::codegen::export::find_symbol(store, name).map_err(|e| anyhow::anyhow!("{}", e))
}

fn open_memory(
    directory: Option<PathBuf>,
    global: bool,
) -> Result<nexus_core::memory::store::MemoryStore> {
    use nexus_core::memory::store::MemoryStore;
    if global {
        return MemoryStore::open_default().map_err(|e| anyhow::anyhow!("{}", e));
    }
    // Prefer project-scoped when -d given or when cwd has/creates .nexus
    let root = project_root(directory);
    MemoryStore::open_project(&root).map_err(|e| anyhow::anyhow!("{}", e))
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
            no_rank,
        } => {
            let root = project_root(directory);
            let config = nexus_core::engine::walker::WalkConfig {
                include_hidden: all,
                ..Default::default()
            };
            let walker = nexus_core::engine::walker::FileWalker::new(&root).with_config(config);

            let results = if no_rank {
                walker.search(&pattern).await?
            } else {
                let scores_path = nexus_core::paths::scores_path();
                let ranking =
                    nexus_core::engine::ranking::RankingEngine::load(&scores_path).ok();
                walker
                    .search_ranked(&pattern, ranking.as_ref())
                    .await?
            };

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
            let stats = indexer
                .index_with_options(
                    &store,
                    nexus_core::codegen::indexer::IndexOptions { force },
                )
                .map_err(|e| anyhow::anyhow!("{}", e))?;

            println!(
                "Indexed {} symbols, {} edges from {} (parsed={}, skipped={}, reused={}) (db: {})",
                stats.symbols,
                stats.edges,
                root.display(),
                stats.files_parsed,
                stats.files_skipped,
                stats.reused,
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
            offline,
        } => {
            handle_ask(&question, directory, verbose, offline)?;
        }
        Command::Mcp { directory } => {
            handle_mcp(directory)?;
        }
    }

    Ok(())
}

fn handle_graph_query(query: GraphQuery) -> Result<()> {
    if let GraphQuery::Export {
        kind,
        query,
        depth,
        directory,
    } = query
    {
        let root = project_root(directory);
        let store = open_code_store(&root)?;
        let value = match kind.as_str() {
            "search" => nexus_core::codegen::export::export_search(&store, &query),
            "explore" => nexus_core::codegen::export::export_explore(&store, &query),
            "impact" => nexus_core::codegen::export::export_impact(&store, &query, depth),
            "pack" => nexus_core::codegen::export::export_pack(&store, &query, depth),
            other => {
                return Err(anyhow::anyhow!(
                    "unknown export kind '{}'; use search|explore|impact|pack",
                    other
                ));
            }
        }
        .map_err(|e| anyhow::anyhow!("{}", e))?;
        println!(
            "{}",
            serde_json::to_string_pretty(&value).map_err(|e| anyhow::anyhow!("{}", e))?
        );
        return Ok(());
    }

    let directory = match &query {
        GraphQuery::Search { directory, .. } => directory.clone(),
        GraphQuery::Callers { directory, .. } => directory.clone(),
        GraphQuery::Callees { directory, .. } => directory.clone(),
        GraphQuery::Impact { directory, .. } => directory.clone(),
        GraphQuery::File { directory, .. } => directory.clone(),
        GraphQuery::Export { directory, .. } => directory.clone(),
    };
    let root = project_root(directory);
    let store = open_code_store(&root)?;

    match query {
        GraphQuery::Search {
            query, json, ..
        } => {
            if json {
                let value = nexus_core::codegen::export::export_search(&store, &query)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(&value).map_err(|e| anyhow::anyhow!("{}", e))?
                );
                return Ok(());
            }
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
        GraphQuery::Impact {
            name,
            depth,
            json,
            ..
        } => {
            if json {
                let value =
                    nexus_core::codegen::export::export_impact(&store, &name, depth)
                        .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(&value).map_err(|e| anyhow::anyhow!("{}", e))?
                );
                return Ok(());
            }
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
        GraphQuery::Export { .. } => unreachable!(),
    }

    Ok(())
}

fn handle_memory(action: MemoryAction) -> Result<()> {
    use nexus_core::memory::search::search_entries;
    use nexus_core::memory::store::MemoryKind;

    match action {
        MemoryAction::Add {
            content,
            kind,
            tags,
            directory,
            global,
        } => {
            let mut store = open_memory(directory, global)?;
            let kind = MemoryKind::parse(&kind).ok_or_else(|| {
                anyhow::anyhow!(
                    "invalid kind '{}'; use fact|decision|gotcha|pattern|note",
                    kind
                )
            })?;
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
        MemoryAction::List {
            json,
            directory,
            global,
        } => {
            let store = open_memory(directory, global)?;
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
        MemoryAction::Search {
            query,
            kind,
            directory,
            global,
        } => {
            let store = open_memory(directory, global)?;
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
        MemoryAction::Forget {
            id,
            directory,
            global,
        } => {
            let mut store = open_memory(directory, global)?;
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

fn handle_ask(
    question: &str,
    directory: Option<PathBuf>,
    verbose: bool,
    offline: bool,
) -> Result<()> {
    use nexus_core::agent::provider::{OpenAiCompat, ProviderConfig};
    use nexus_core::agent::session::{AgentSession, OfflineAgentSession};

    let root = project_root(directory);
    let store = open_code_store(&root).ok();
    let memory = nexus_core::memory::store::MemoryStore::open_project(&root).ok();

    let reply = if offline {
        let session = OfflineAgentSession {
            project_root: &root,
            store: store.as_ref(),
            memory: memory.as_ref(),
        };
        session.run(question).map_err(|e| anyhow::anyhow!("{}", e))?
    } else {
        let config = ProviderConfig::from_env().map_err(|e| anyhow::anyhow!("{}", e))?;
        let provider = OpenAiCompat::new(config).map_err(|e| anyhow::anyhow!("{}", e))?;
        let session = AgentSession {
            provider: &provider,
            project_root: &root,
            store: store.as_ref(),
            memory: memory.as_ref(),
            max_tool_rounds: 3,
        };
        session.run(question).map_err(|e| anyhow::anyhow!("{}", e))?
    };

    if verbose {
        for t in &reply.tool_traces {
            eprintln!("{}", t);
        }
    }
    println!("{}", reply.text);
    Ok(())
}

fn handle_mcp(directory: Option<PathBuf>) -> Result<()> {
    let root = project_root(directory);
    let store = open_code_store(&root).ok();
    let memory = nexus_core::memory::store::MemoryStore::open_project(&root).ok();
    let ctx = nexus_core::mcp::McpContext {
        project_root: &root,
        store: store.as_ref(),
        memory: memory.as_ref(),
    };
    // If stdin is a TTY, print help instead of blocking forever.
    if atty_stdin() {
        println!("Nexus MCP server (stdio JSON-RPC)");
        println!("Methods: initialize, tools/list, tools/call, ping");
        println!("Tools: graph_search, graph_explore, graph_impact, memory_search");
        println!("Pipe JSON-RPC requests on stdin (one JSON object per line).");
        println!("Example: echo '{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\"}}' | nexus mcp");
        return Ok(());
    }
    nexus_core::mcp::run_stdio_server(&ctx).map_err(|e| anyhow::anyhow!("{}", e))
}

fn atty_stdin() -> bool {
    use std::io::IsTerminal;
    std::io::stdin().is_terminal()
}

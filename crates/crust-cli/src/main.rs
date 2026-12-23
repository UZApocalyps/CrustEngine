//! `crust` : outil en ligne de commande de CrustEngine (phases 1 et 5).

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use crust_core::platform::{MemoryRegion, RegionKind, RegionState};
use crust_core::pointer::{
    filter_chains, pointer_size, scan_pointers, Expected, PointerPath, PointerScanOptions,
    PointerScanResults,
};
use crust_core::process::{list_processes, open_by_name, open_by_pid, Process};
use crust_core::region::{filter_regions, RegionFilter};
use crust_core::scan::ScanControl;
use crust_core::value::{parse_address, ScanType, Value, ValueType};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "crust",
    about = "CrustEngine : scanner de mémoire (CLI)",
    version
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Liste les processus
    Ps {
        /// Ne garde que les noms contenant ce texte (insensible à la casse)
        #[arg(long)]
        filter: Option<String>,
    },
    /// Liste les modules chargés d'un processus
    Modules {
        /// PID ou nom du processus
        target: String,
    },
    /// Liste les régions mémoire d'un processus
    Regions {
        /// PID ou nom du processus
        target: String,
        /// Inclut aussi les régions non inscriptibles
        #[arg(long)]
        all_protections: bool,
        /// Inclut les régions exécutables
        #[arg(long)]
        exec: bool,
        /// Exclut les régions MEM_IMAGE
        #[arg(long)]
        no_image: bool,
        /// Exclut les régions MEM_MAPPED
        #[arg(long)]
        no_mapped: bool,
        /// Exclut les régions MEM_PRIVATE
        #[arg(long)]
        no_private: bool,
    },
    /// Lit une valeur à une adresse
    Read {
        /// PID ou nom du processus
        target: String,
        /// Adresse (hexa, ex. 0x1F2A3B4C)
        address: String,
        /// Type : u8 i8 u16 i16 u32 i32 u64 i64 f32 f64
        r#type: String,
    },
    /// Écrit une valeur à une adresse
    Write {
        /// PID ou nom du processus
        target: String,
        /// Adresse (hexa, ex. 0x1F2A3B4C)
        address: String,
        /// Type : u8 i8 u16 i16 u32 i32 u64 i64 f32 f64
        r#type: String,
        /// Valeur (décimal, ou 0x... pour les entiers)
        value: String,
    },
    /// Cherche les chaînes de pointeurs qui mènent à une adresse
    Ptrscan {
        /// PID ou nom du processus
        target: String,
        /// Adresse cherchée (hexa)
        address: String,
        /// Profondeur maximale
        #[arg(long, default_value_t = 5)]
        depth: usize,
        /// Décalage maximal (hexa)
        #[arg(long, default_value = "0x1000")]
        max_offset: String,
        /// Nombre maximal de chaînes
        #[arg(long, default_value_t = 10_000)]
        max_results: usize,
        /// Fichier JSON des résultats
        #[arg(short, long)]
        out: PathBuf,
    },
    /// Garde les chaînes d'un fichier qui mènent encore à l'adresse ou à la valeur attendue
    Ptrfilter {
        /// PID ou nom du processus (relancé)
        target: String,
        /// Fichier JSON produit par ptrscan
        file: PathBuf,
        /// Adresse attendue (hexa)
        #[arg(long)]
        address: Option<String>,
        /// Valeur attendue (avec --type)
        #[arg(long)]
        value: Option<String>,
        /// Type de la valeur
        #[arg(long, default_value = "i32")]
        r#type: String,
        /// Fichier JSON filtré (sinon le fichier d'entrée est remplacé)
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// Résout un chemin de pointeurs et affiche chaque niveau
    Ptrread {
        /// PID ou nom du processus
        target: String,
        /// Chemin, ex. "test-target.exe"+0x1234 -> +0x10 -> +0x8
        path: String,
        /// Type de la valeur finale
        #[arg(long, default_value = "i32")]
        r#type: String,
    },
}

fn open(target: &str) -> Result<Process> {
    let p = match target.parse::<u32>() {
        Ok(pid) => open_by_pid(pid),
        Err(_) => open_by_name(target),
    };
    p.with_context(|| format!("impossible d'ouvrir le processus « {target} »"))
}

fn print_table(headers: &[&str], rows: &[Vec<String>]) {
    let mut widths: Vec<usize> = headers.iter().map(|h| h.chars().count()).collect();
    for r in rows {
        for (i, c) in r.iter().enumerate() {
            widths[i] = widths[i].max(c.chars().count());
        }
    }
    let line = |cells: Vec<&str>| {
        let s: Vec<String> = cells
            .iter()
            .enumerate()
            .map(|(i, c)| format!("{:<w$}", c, w = widths[i]))
            .collect();
        println!("{}", s.join("  ").trim_end());
    };
    line(headers.to_vec());
    println!(
        "{}",
        "-".repeat(widths.iter().sum::<usize>() + 2 * (widths.len() - 1))
    );
    for r in rows {
        line(r.iter().map(String::as_str).collect());
    }
}

fn region_row(r: &MemoryRegion) -> Vec<String> {
    vec![
        format!("{:#018x}", r.base),
        format!("{:#x}", r.size),
        r.protection.short(),
        match r.state {
            RegionState::Commit => "COMMIT",
            RegionState::Reserve => "RESERVE",
            RegionState::Free => "FREE",
        }
        .to_string(),
        match r.kind {
            RegionKind::Image => "IMAGE",
            RegionKind::Mapped => "MAPPED",
            RegionKind::Private => "PRIVATE",
        }
        .to_string(),
    ]
}

fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Ps { filter } => {
            let needle = filter.map(|f| f.to_lowercase());
            let mut list = list_processes().context("impossible de lister les processus")?;
            list.retain(|p| {
                needle
                    .as_ref()
                    .is_none_or(|n| p.name.to_lowercase().contains(n))
            });
            list.sort_by_key(|p| p.pid);
            let rows: Vec<Vec<String>> = list
                .iter()
                .map(|p| vec![p.pid.to_string(), p.name.clone(), p.arch.to_string()])
                .collect();
            print_table(&["PID", "NOM", "ARCH"], &rows);
            println!("{} processus", rows.len());
        }
        Command::Modules { target } => {
            let p = open(&target)?;
            let mods = p.modules().context("impossible de lister les modules")?;
            let rows: Vec<Vec<String>> = mods
                .iter()
                .map(|m| {
                    vec![
                        m.name.clone(),
                        format!("{:#018x}", m.base),
                        format!("{:#x}", m.size),
                        m.path.display().to_string(),
                    ]
                })
                .collect();
            print_table(&["MODULE", "BASE", "TAILLE", "CHEMIN"], &rows);
            println!("{} modules", rows.len());
        }
        Command::Regions {
            target,
            all_protections,
            exec,
            no_image,
            no_mapped,
            no_private,
        } => {
            let p = open(&target)?;
            let all = p.regions().context("impossible d'énumérer les régions")?;
            let filter = RegionFilter {
                writable_only: !all_protections,
                include_executable: exec,
                include_image: !no_image,
                include_mapped: !no_mapped,
                include_private: !no_private,
            };
            let kept = filter_regions(&all, &filter);
            let rows: Vec<Vec<String>> = kept.iter().map(region_row).collect();
            print_table(&["BASE", "TAILLE", "PROT", "ETAT", "TYPE"], &rows);
            let total: usize = kept.iter().map(|r| r.size).sum();
            println!("{} régions, {} Kio", rows.len(), total / 1024);
        }
        Command::Read {
            target,
            address,
            r#type,
        } => {
            let ty = ValueType::parse(&r#type)?;
            let addr = parse_address(&address)?;
            let p = open(&target)?;
            let v = p.read_value(addr, ty)?;
            println!("{addr:#x} ({ty}) = {v}");
        }
        Command::Write {
            target,
            address,
            r#type,
            value,
        } => {
            let ty = ValueType::parse(&r#type)?;
            let addr = parse_address(&address)?;
            let val = Value::parse(ty, &value)?;
            let p = open(&target)?;
            p.write_value(addr, &val)?;
            println!("{addr:#x} ({ty}) <- {val}");
        }
        Command::Ptrscan {
            target,
            address,
            depth,
            max_offset,
            max_results,
            out,
        } => {
            let addr = parse_address(&address)?;
            let p = open(&target)?;
            let modules = p.modules().context("impossible de lister les modules")?;
            let opts = PointerScanOptions {
                max_depth: depth,
                max_offset: parse_address(&max_offset)?,
                max_results,
                pointer_size: pointer_size(p.arch()),
                ..Default::default()
            };
            let started = std::time::Instant::now();
            let mut r = scan_pointers(p.memory(), &modules, addr, &opts, &ScanControl::new())?;
            r.process = p.name().to_string();
            r.save(&out)?;
            for c in r.chains.iter().take(20) {
                println!("{c}");
            }
            println!(
                "{} chaîne(s){} en {:.2} s (carte : {} pointeurs, {} adresses visitées) -> {}",
                r.chains.len(),
                if r.truncated {
                    " (limite atteinte)"
                } else {
                    ""
                },
                started.elapsed().as_secs_f64(),
                r.map_entries,
                r.nodes,
                out.display()
            );
        }
        Command::Ptrfilter {
            target,
            file,
            address,
            value,
            r#type,
            out,
        } => {
            let expected = match (address, value) {
                (Some(a), None) => Expected::Address(parse_address(&a)?),
                (None, Some(v)) => Expected::Bytes(ScanType::parse(&r#type)?.encode(&v)?),
                _ => anyhow::bail!("indiquez --address ou --value (une seule)"),
            };
            let mut r = PointerScanResults::load(&file)?;
            let p = open(&target)?;
            let modules = p.modules().context("impossible de lister les modules")?;
            let before = r.chains.len();
            r.chains = filter_chains(
                &r.chains,
                p.memory(),
                &modules,
                pointer_size(p.arch()),
                &expected,
                &ScanControl::new(),
            )?;
            let dest = out.unwrap_or(file);
            r.save(&dest)?;
            for c in r.chains.iter().take(20) {
                println!("{c}");
            }
            println!(
                "{} chaîne(s) gardée(s) sur {before} -> {}",
                r.chains.len(),
                dest.display()
            );
        }
        Command::Ptrread {
            target,
            path,
            r#type,
        } => {
            let ty = ValueType::parse(&r#type)?;
            let path = PointerPath::parse(&path)?;
            let p = open(&target)?;
            let modules = p.modules().context("impossible de lister les modules")?;
            let res = path.resolve(p.memory(), &modules, pointer_size(p.arch()));
            if let Some(b) = res.base {
                println!("base          = {b:#x}");
            }
            for (i, st) in res.steps.iter().enumerate() {
                let read = st.read.map_or("??".into(), |v| format!("{v:#x}"));
                let next = st.next.map_or("??".into(), |v| format!("{v:#x}"));
                let off = if st.offset < 0 {
                    format!("-{:#x}", st.offset.unsigned_abs())
                } else {
                    format!("+{:#x}", st.offset)
                };
                println!("niveau {}  [{:#x}] = {read}  {off} -> {next}", i + 1, st.at);
            }
            let addr = res.result()?;
            let v = p.read_value(addr, ty)?;
            println!("{path} = {v} @ {addr:#x}");
        }
    }
    Ok(())
}

fn main() {
    if let Err(e) = run(Cli::parse()) {
        eprintln!("Erreur : {e:#}");
        std::process::exit(1);
    }
}

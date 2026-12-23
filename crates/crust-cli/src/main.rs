//! `crust` : outil en ligne de commande de CrustEngine (phase 1).

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use crust_core::platform::{MemoryRegion, RegionKind, RegionState};
use crust_core::process::{list_processes, open_by_name, open_by_pid, Process};
use crust_core::region::{filter_regions, RegionFilter};
use crust_core::value::{parse_address, Value, ValueType};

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
    }
    Ok(())
}

fn main() {
    if let Err(e) = run(Cli::parse()) {
        eprintln!("Erreur : {e:#}");
        std::process::exit(1);
    }
}

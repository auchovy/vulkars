// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! `vulkars-server` 可执行入口：读取配置、启动内核并监听 HTTP/SSE。

use std::error::Error;
use std::path::PathBuf;
use std::process::ExitCode;

use kernel::Kernel;
use tokio::net::TcpListener;

use server::config;

const USAGE: &str = "用法: vulkars-server [--config <path>]";

enum Args {
    Run(Option<PathBuf>),
    Help,
}

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("vulkars-server: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), Box<dyn Error>> {
    let path = match parse_args(std::env::args().skip(1))? {
        Args::Run(path) => path,
        Args::Help => {
            println!("{USAGE}");
            return Ok(());
        }
    };
    let config = config::load(path.as_deref())?;
    let address = config.address();
    let kernel = Kernel::new(config.kernel).await?;
    let listener = TcpListener::bind(&address).await?;
    let local = listener.local_addr()?;
    println!("vulkars-server listening on http://{local}");
    let options = server::ServerOptions {
        password: config.password,
        cors: config.cors,
        urls: server::connection_urls(&config.host, local.port()),
    };
    server::serve_with_options(listener, kernel, options).await?;
    Ok(())
}

fn parse_args(args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut config = None;
    let mut args = args.peekable();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" => {
                let value = args.next().ok_or("--config requires a path")?;
                config = Some(PathBuf::from(value));
            }
            "--help" | "-h" => return Ok(Args::Help),
            other => return Err(format!("unknown argument `{other}`\n{USAGE}")),
        }
    }
    Ok(Args::Run(config))
}

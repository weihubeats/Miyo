//! miyo-demo 命令行入口：
//!
//! * `miyo-demo serve [--port N]`——启动本地电商 Demo API（默认 4050）；
//! * `miyo-demo seed [--reset]`——向 dev 应用库补种电商 Demo 数据
//!   （目录 / 场景 / 套件 / 环境；`--reset` 先删除 Demo 实体重建；
//!   仅 debug 构建可用，miyo-storage 的 seed 模块在 release 下不编译）；
//! * `miyo-demo reset-data`——清空 Demo API 业务数据（恢复固定种子）。

use miyo_demo::DEFAULT_DEMO_PORT;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("serve");
    let port_arg = args
        .windows(2)
        .find(|w| w[0] == "--port")
        .and_then(|w| w[1].parse::<u16>().ok());

    let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
    match cmd {
        "serve" => {
            let port = port_arg
                .or_else(|| {
                    std::env::var("MIYO_DEMO_PORT")
                        .ok()
                        .and_then(|p| p.parse().ok())
                })
                .unwrap_or(DEFAULT_DEMO_PORT);
            runtime.block_on(async move {
                let handle = miyo_demo::serve(port).await.expect("启动 Demo API 失败");
                println!("[miyo-demo] 电商 Demo API 已启动：{}", handle.base_url);
                println!("[miyo-demo] 健康检查：{}/api/demo/health", handle.base_url);
                println!(
                    "[miyo-demo] 数据重置：POST {}/api/demo/reset",
                    handle.base_url
                );
                println!("[miyo-demo] Ctrl-C 退出");
                tokio::signal::ctrl_c().await.expect("监听 Ctrl-C 失败");
                handle.stop();
                println!("[miyo-demo] 已停止");
            });
        }
        "seed" => {
            #[cfg(debug_assertions)]
            {
                let reset = args.iter().any(|a| a == "--reset");
                runtime.block_on(async move {
                    let db_path = miyo_storage::db::database_path();
                    let pool = miyo_storage::db::init_db(&db_path)
                        .await
                        .expect("打开应用库失败");
                    let report = if reset {
                        miyo_storage::seed::ecom::reset_ecom_demo(&pool)
                            .await
                            .expect("重置电商 Demo 失败")
                    } else {
                        miyo_storage::seed::ecom::seed_ecom_demo(&pool)
                            .await
                            .expect("补种电商 Demo 失败")
                    };
                    println!(
                        "[miyo-demo] seed 完成（{}）：目录 {} · 场景 新建 {} / 更新 {} / 跳过(用户已改) {} · 套件 {}",
                        if reset { "重置" } else { "补种" },
                        report.folders,
                        report.scenarios_created,
                        report.scenarios_updated,
                        report.scenarios_skipped_user_modified,
                        report.suites,
                    );
                });
            }
            #[cfg(not(debug_assertions))]
            {
                eprintln!("[miyo-demo] seed 仅开发构建可用（release 不编译 seed 模块）");
                std::process::exit(2);
            }
        }
        "reset-data" => {
            runtime.block_on(async move {
                let db_path = miyo_demo::state::demo_db_path();
                let pool = miyo_demo::open_db_for_cli(&db_path).await;
                let seed = miyo_demo::state::DemoState::seed();
                miyo_demo::save_state_for_cli(&pool, &seed).await;
                println!(
                    "[miyo-demo] Demo API 业务数据已恢复固定种子：{}",
                    db_path.display()
                );
            });
        }
        other => {
            eprintln!("用法：miyo-demo [serve [--port N] | seed [--reset] | reset-data]");
            if other != "help" && other != "--help" && other != "-h" {
                std::process::exit(2);
            }
        }
    }
}

//! Claude subprocess 测试
//!
//! 测试 Claude CLI 的 stdin/stdout 格式

use std::process::{Command, Stdio};
use std::io::{BufRead, BufReader, Write};

fn main() {
    println!("=== Claude Subprocess Test ===\n");

    // 测试 1：检查 claude 是否存在
    println!("[Test 1] Check if 'claude' command exists...");
    let version = Command::new("claude")
        .arg("--version")
        .output();

    match version {
        Ok(output) => {
            println!("  stdout: {}", String::from_utf8_lossy(&output.stdout));
            println!("  stderr: {}", String::from_utf8_lossy(&output.stderr));
        }
        Err(e) => {
            println!("  ERROR: {}", e);
            println!("  Claude CLI not found. Exiting.");
            return;
        }
    }

    // 测试 2：单次调用使用 -p/--print
    println!("\n[Test 2] Single call with -p (print mode)...");
    let single = Command::new("claude")
        .arg("-p")
        .arg("Say hello in one word")
        .output();

    match single {
        Ok(output) => {
            println!("  stdout (len={}):", output.stdout.len());
            println!("  ---");
            println!("{}", String::from_utf8_lossy(&output.stdout));
            println!("  ---");
            println!("  stderr (len={}):", output.stderr.len());
            println!("{}", String::from_utf8_lossy(&output.stderr));
        }
        Err(e) => {
            println!("  ERROR: {}", e);
        }
    }

    // 测试 3：单次调用使用 stream-json 输出格式
    println!("\n[Test 3] Single call with stream-json output format...");
    let stream_json = Command::new("claude")
        .arg("-p")
        .arg("--output-format")
        .arg("stream-json")
        .arg("Say hello in Chinese")
        .output();

    match stream_json {
        Ok(output) => {
            println!("  stdout (len={}):", output.stdout.len());
            println!("  ---");
            // 尝试解析每一行 JSON
            let stdout_str = String::from_utf8_lossy(&output.stdout);
            for line in stdout_str.lines() {
                if line.is_empty() { continue; }
                println!("  JSON line: {}", line);
                // 尝试解析 JSON
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
                    println!("   Parsed: {:?}", json);
                }
            }
            println!("  ---");
            println!("  stderr (len={}):", output.stderr.len());
            println!("{}", String::from_utf8_lossy(&output.stderr));
        }
        Err(e) => {
            println!("  ERROR: {}", e);
        }
    }

    // 测试 4：交互式进程（使用 stream-json input/output）
    println!("\n[Test 4] Interactive subprocess with stream-json...");
    println!("  Starting claude process with --print --output-format stream-json --input-format stream-json...");

    let child = Command::new("claude")
        .arg("-p")
        .arg("--output-format")
        .arg("stream-json")
        .arg("--input-format")
        .arg("stream-json")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();

    match child {
        Ok(mut child) => {
            // 获取 stdin 和 stdout
            let stdin = child.stdin.as_mut().expect("Failed to get stdin");
            let stdout = child.stdout.as_mut().expect("Failed to get stdout");
            let stderr = child.stderr.as_mut().expect("Failed to get stderr");

            // 发送 JSON 格式的用户消息
            println!("  Writing to stdin (stream-json format)...");
            let user_msg = serde_json::json!({
                "type": "user_message",
                "content": "What is 2+2?"
            });
            stdin.write_all(user_msg.to_string().as_bytes()).expect("Write failed");
            stdin.write_all(b"\n").expect("Write newline failed");
            stdin.flush().expect("Flush failed");

            // 读取 stdout
            println!("  Reading stdout...");
            let mut stdout_reader = BufReader::new(stdout);
            let mut stdout_content = String::new();

            // 读取几行（可能需要等待）
            for i in 0..20 {
                let mut line = String::new();
                match stdout_reader.read_line(&mut line) {
                    Ok(0) => {
                        println!("  EOF at line {}", i);
                        break;
                    }
                    Ok(_) => {
                        println!("  stdout line {}: {}", i, line.trim());
                        stdout_content.push_str(&line);
                    }
                    Err(e) => {
                        println!("  stdout read error: {}", e);
                        break;
                    }
                }
            }

            // 读取 stderr
            println!("  Reading stderr...");
            let mut stderr_reader = BufReader::new(stderr);
            for _ in 0..5 {
                let mut line = String::new();
                match stderr_reader.read_line(&mut line) {
                    Ok(0) => break,
                    Ok(_) => println!("  stderr: {}", line.trim()),
                    Err(e) => {
                        println!("  stderr read error: {}", e);
                        break;
                    }
                }
            }

            // 关闭进程
            println!("  Closing subprocess...");
            let _ = child.kill();
            let _ = child.wait();

            println!("  Total stdout content length: {}", stdout_content.len());
        }
        Err(e) => {
            println!("  ERROR starting subprocess: {}", e);
        }
    }

    println!("\n=== Test Complete ===");
}
//! Run Directory
//!
//! 创建 RUN 目录 + 生成 env.sh + 写入 msg.md。
//! trace.jsonl 由 runner.sh 写入（external_call_started/completed），
//! 以及由 api crate 的 tracer 写入（run_started/run_completed）。

use std::path::{Path, PathBuf};
use std::fs;
use artifacttrace_core::RunnerEnv;
use crate::error::ExecutorError;

/// RUN 目录
pub struct RunDir {
    pub path: PathBuf,
}

impl RunDir {
    /// 创建 RUN 目录（直接在 base_dir 下创建 run_id 目录）
    pub fn create(base_dir: &Path, run_id: &str) -> Result<Self, ExecutorError> {
        let run_dir = base_dir.join(run_id);

        fs::create_dir_all(&run_dir)
            .map_err(|e| ExecutorError::IoError(format!("创建 RUN 目录失败: {}", e)))?;

        Ok(Self { path: run_dir })
    }

    /// 写入 env.sh
    pub fn write_env(&self, env: &RunnerEnv) -> Result<(), ExecutorError> {
        let env_sh_path = self.path.join("env.sh");
        let content = env.to_env_sh();

        fs::write(&env_sh_path, content)
            .map_err(|e| ExecutorError::IoError(format!("写入 env.sh 失败: {}", e)))?;

        Ok(())
    }

    /// 写入 msg.md
    pub fn write_msg(&self, msg: &str) -> Result<(), ExecutorError> {
        // 确保 input 目录存在
        let input_dir = self.path.join("input");
        fs::create_dir_all(&input_dir)
            .map_err(|e| ExecutorError::IoError(format!("创建 input 目录失败: {}", e)))?;

        let msg_path = input_dir.join("msg.md");
        fs::write(&msg_path, msg)
            .map_err(|e| ExecutorError::IoError(format!("写入 msg.md 失败: {}", e)))?;

        Ok(())
    }

    /// trace.jsonl 路径
    pub fn trace_path(&self) -> PathBuf {
        self.path.join("trace.jsonl")
    }

    /// summary.txt 路径
    pub fn summary_path(&self) -> PathBuf {
        self.path.join("SUMMARY.txt")
    }
}
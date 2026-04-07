#!/bin/bash
# 以调试模式运行，debug 级别日志输出到 at.log
RUST_LOG=debug ../target/release/at serve --settings ./.at/settings.json 2>&1 | tee at.log
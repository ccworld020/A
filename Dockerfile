# 多阶段构建：第一阶段用于编译Rust应用
FROM rustlang/rust:nightly-slim AS builder

# 配置国内apt源（阿里云镜像）- 提高软件包下载速度
RUN sed -i 's/deb.debian.org/mirrors.aliyun.com/g' /etc/apt/sources.list.d/debian.sources && \
    sed -i 's/security.debian.org/mirrors.aliyun.com/g' /etc/apt/sources.list.d/debian.sources

# 安装musl-tools用于静态链接
RUN apt-get update && apt-get install -y \
    musl-tools \
    pkg-config \
    libssl-dev \
    default-libmysqlclient-dev \
    build-essential \
    && rm -rf /var/lib/apt/lists/*

# 添加musl目标
RUN rustup target add x86_64-unknown-linux-musl

# 设置工作目录
WORKDIR /app

# 复制Cargo.toml和Cargo.lock（如果存在）
COPY Cargo.toml Cargo.lock ./

# 复制源代码
COPY src ./src

# 构建release版本，使用musl静态链接
RUN cargo build --release --target x86_64-unknown-linux-musl

# 第二阶段：运行时镜像
FROM debian:bookworm-slim

# 配置国内apt源（阿里云镜像）- 提高软件包下载速度
RUN sed -i 's/deb.debian.org/mirrors.aliyun.com/g' /etc/apt/sources.list.d/debian.sources && \
    sed -i 's/security.debian.org/mirrors.aliyun.com/g' /etc/apt/sources.list.d/debian.sources

# 安装运行时依赖
RUN apt-get update && apt-get install -y \
    ca-certificates \
    libssl3 \
    ffmpeg \
    curl \
    && rm -rf /var/lib/apt/lists/*

# 创建非root用户
RUN useradd -r -s /bin/false appuser

# 设置工作目录
WORKDIR /app

# 从构建阶段复制编译好的二进制文件
COPY --from=builder /app/target/x86_64-unknown-linux-musl/release/A /app/A

# 复制配置文件模板（实际运行时需要挂载或通过环境变量提供）
COPY config.toml /app/config.toml

# 更改文件所有权
RUN chown appuser:appuser /app/A

# 切换到非root用户
USER appuser

# 暴露端口
EXPOSE 8080

# 健康检查
HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
    CMD curl -f http://localhost:8080/health || exit 1

# 启动应用
CMD ["./A"]

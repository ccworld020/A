# Multi-stage build: First stage for compiling Rust application
FROM rustlang/rust:nightly-slim AS builder

# Configure Chinese apt sources (Alibaba Cloud mirror) - improve package download speed
RUN sed -i 's/deb.debian.org/mirrors.aliyun.com/g' /etc/apt/sources.list.d/debian.sources && \
    sed -i 's/security.debian.org/mirrors.aliyun.com/g' /etc/apt/sources.list.d/debian.sources

# Install musl-tools for static linking
RUN apt-get update && apt-get install -y \
    musl-tools \
    pkg-config \
    libssl-dev \
    default-libmysqlclient-dev \
    build-essential \
    && rm -rf /var/lib/apt/lists/*

# 添加musl目标
RUN rustup target add x86_64-unknown-linux-musl

# Set working directory
WORKDIR /app

# Copy Cargo.toml and Cargo.lock (if exists)
COPY Cargo.toml Cargo.lock ./

# Copy source code
COPY src ./src

# Build release version with musl static linking
RUN cargo build --release --target x86_64-unknown-linux-musl

# Second stage: Runtime image
FROM debian:bookworm-slim

# Configure Chinese apt sources (Alibaba Cloud mirror) - improve package download speed
RUN sed -i 's/deb.debian.org/mirrors.aliyun.com/g' /etc/apt/sources.list.d/debian.sources && \
    sed -i 's/security.debian.org/mirrors.aliyun.com/g' /etc/apt/sources.list.d/debian.sources

# Install runtime dependencies
RUN apt-get update && apt-get install -y \
    ca-certificates \
    libssl3 \
    ffmpeg \
    curl \
    && rm -rf /var/lib/apt/lists/*

# Create non-root user
RUN useradd -r -s /bin/false appuser

# Set working directory
WORKDIR /app

# Copy compiled binary from build stage
COPY --from=builder /app/target/x86_64-unknown-linux-musl/release/A /app/A

# Copy config template (actual runtime config should be mounted or provided via env vars)
COPY config.toml /app/config.toml

# Change file ownership
RUN chown appuser:appuser /app/A

# Switch to non-root user
USER appuser

# Expose port
EXPOSE 8080

# Health check
HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
    CMD curl -f http://localhost:8080/health || exit 1

# Start application
CMD ["./A"]

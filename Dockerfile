# syntax=docker/dockerfile:1
# 构建：docker build -t read-nas:0.2.1 .
# 运行：docker run -d -p 8080:8080 -v /vol1/books:/books -v read-data:/data read-nas:0.2.1

FROM rust:1-bookworm AS builder
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY core core
COPY server server
RUN cargo build --release -p read-server \
    && strip target/release/read-server

FROM debian:bookworm-slim
# 服务无出站 HTTPS 请求，无需安装额外软件包；以 UID 10001 非 root 运行。
RUN mkdir -p /books /data && chown -R 10001:10001 /books /data
COPY --from=builder /src/target/release/read-server /usr/local/bin/read-server

ENV READ_LISTEN=0.0.0.0:8080 \
    READ_BOOKS_DIR=/books \
    READ_DATA_DIR=/data
VOLUME ["/books", "/data"]
EXPOSE 8080
USER 10001
ENTRYPOINT ["/usr/local/bin/read-server"]

# Legacy glibc 2.31 build environment for Kylin V10 / Ubuntu 20.04 class systems.
# Used by scripts/build-linux-ubuntu2004.sh.
FROM ubuntu:20.04

ARG HTTP_PROXY
ARG HTTPS_PROXY
ARG NO_PROXY
ARG http_proxy
ARG https_proxy
ARG no_proxy

ENV DEBIAN_FRONTEND=noninteractive

RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential cmake pkg-config nasm ca-certificates \
    libssl-dev libudev-dev libwayland-dev libxkbcommon-dev \
    libx11-dev libxcb1-dev libxcb-render0-dev libxcb-shm0-dev \
    libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev libfontconfig1-dev \
    rpm \
    && rm -rf /var/lib/apt/lists/*

# Cross toolchain used by scripts/build-linux-ubuntu2004-arm64.sh. The actual
# glibc 2.31 target libraries come from Ubuntu 20.04's libc6-dev-arm64-cross.
RUN apt-get update && apt-get install -y --no-install-recommends \
    gcc-aarch64-linux-gnu g++-aarch64-linux-gnu libc6-dev-arm64-cross \
    && rm -rf /var/lib/apt/lists/*

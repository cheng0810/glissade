# Builds the libmpv that Glissade is developed against, for Linux x64. Run fetch-mpv.sh.
# Debian 12, so that it also runs on systems with an older glibc, from 2.36 on.
FROM debian:bookworm-slim AS tools
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    build-essential ca-certificates cmake git nasm ninja-build pkg-config python3-pip \
    libasound2-dev libbz2-dev libdrm-dev libegl-dev libfontconfig-dev libfreetype-dev \
    libfribidi-dev libgl-dev libharfbuzz-dev liblzma-dev libpulse-dev libva-dev libvdpau-dev \
    libx11-dev libxext-dev libxpresent-dev libxrandr-dev libxss-dev zlib1g-dev \
    && pip3 install --break-system-packages meson==1.9.1 jinja2==3.1.6
ENV PKG_CONFIG_PATH=/out/lib/pkgconfig
# The commit is what git verifies, so a moved tag cannot change what is built.
RUN printf '%s\n' '#!/bin/sh -e' 'git init -q "$3" && cd "$3"' \
    'git fetch -q --depth 1 "$1" "$2" && git checkout -q FETCH_HEAD' \
    'test "$(git rev-parse HEAD)" = "$2"' > /usr/local/bin/source-of \
    && chmod +x /usr/local/bin/source-of
ARG JOBS=8

FROM tools AS dav1d
RUN source-of https://github.com/videolan/dav1d fea5342874fecce9020b0580073962b1e4999b15 /src
RUN cd /src && meson setup b --prefix=/out --libdir=lib --buildtype=release \
    -Ddefault_library=static -Db_staticpic=true -Denable_tools=false -Denable_tests=false \
    && nice ninja -C b -j$JOBS install

# Without it, long lines in Chinese and Japanese, which have no spaces, are not broken.
FROM tools AS libass
RUN source-of https://github.com/adah1972/libunibreak 304585d8e2d63187507368d612c3d5fff1486368 /unibreak
RUN cd /unibreak/src && cc -O2 -fPIC -c unibreakbase.c unibreakdef.c linebreak.c linebreakdata.c \
    linebreakdef.c eastasianwidthdef.c emojidef.c graphemebreak.c wordbreak.c \
    && mkdir -p /out/lib/pkgconfig /out/include && ar rcs /out/lib/libunibreak.a *.o \
    && cp *.h /out/include && printf '%s\n' 'Name: libunibreak' 'Description: Line breaking' \
    'Version: 6.1' 'Libs: -L/out/lib -lunibreak' 'Cflags: -I/out/include' \
    > /out/lib/pkgconfig/libunibreak.pc
RUN source-of https://github.com/libass/libass 4a05d8127f525943ebf45fdc6497c9e665947f0d /src
RUN cd /src && meson setup b --prefix=/out --libdir=lib --buildtype=release \
    -Ddefault_library=static -Db_staticpic=true -Dlibunibreak=enabled \
    && nice ninja -C b -j$JOBS install

FROM tools AS uchardet
RUN source-of https://gitlab.freedesktop.org/uchardet/uchardet.git ae6302a016088ad07177f86d417b20010053632b /src
RUN cmake -S /src -B /src/b -G Ninja -DCMAKE_INSTALL_PREFIX=/out -DCMAKE_INSTALL_LIBDIR=lib \
    -DCMAKE_BUILD_TYPE=Release -DCMAKE_POSITION_INDEPENDENT_CODE=ON -DBUILD_SHARED_LIBS=OFF \
    -DBUILD_BINARY=OFF && nice ninja -C /src/b -j$JOBS install

FROM tools AS libplacebo
RUN source-of https://github.com/haasn/libplacebo 275f7dea27924cdd34ab2e6c20e448b6bc4fab65 /src
RUN cd /src && git submodule update --init --depth 1 --recursive \
    && meson setup b --prefix=/out --libdir=lib --buildtype=release \
    -Ddefault_library=static -Db_staticpic=true -Dvulkan=disabled -Dopengl=enabled \
    -Dshaderc=disabled -Dglslang=disabled -Dlcms=disabled -Ddemos=false -Dtests=false \
    && nice ninja -C b -j$JOBS install

FROM tools AS ffmpeg
RUN source-of https://github.com/FFmpeg/nv-codec-headers 0a6fba9a2820628b8103464f4c8753ee05838baa /nv \
    && make -C /nv PREFIX=/out install
RUN source-of https://github.com/FFmpeg/FFmpeg a08586ab61540afbf523538f6896af8969a22483 /src
COPY --from=dav1d /out /out
RUN cd /src && ./configure --prefix=/out --enable-gpl --enable-version3 --enable-pic \
    --enable-static --disable-shared --disable-programs --disable-doc --disable-debug \
    --disable-encoders --enable-encoder=png,mjpeg --disable-muxers --disable-devices \
    --disable-network --enable-libdav1d --enable-ffnvcodec --enable-nvdec --enable-cuvid \
    --enable-vaapi --enable-vdpau --pkg-config-flags=--static \
    || { tail -40 ffbuild/config.log; exit 1; }
RUN cd /src && nice make -j$JOBS install

# Few desktops have this one, and Debian's archive cannot go into a shared library.
FROM tools AS xpresent
RUN source-of https://gitlab.freedesktop.org/xorg/lib/libxpresent.git 37507b5f44332accfb1064ee69a4f6a833994747 /src
RUN cd /src && cc -O2 -fPIC -Iinclude -c src/*.c && mkdir -p /out/lib \
    && ar rcs /out/lib/libXpresent.a *.o

FROM tools AS mpv
COPY --from=ffmpeg /out /out
COPY --from=libass /out /out
COPY --from=uchardet /out /out
COPY --from=libplacebo /out /out
COPY --from=xpresent /out/lib/libXpresent.a /usr/local/lib/
RUN source-of https://github.com/mpv-player/mpv afd386480c27e8556e9fdef503a9ca82ab754d4f /src
# Only what is built above goes into the library. The system's own libraries stay shared,
# but for one that few desktops have.
RUN cd /usr/lib/x86_64-linux-gnu && rm libXpresent.so libXpresent.a \
    && ln -s /usr/local/lib/libXpresent.a . && for file in *.a; do \
    if [ -e "${file%.a}.so" ]; then rm "$file"; fi; done
# Everything asked for is required, so that a missing one ends the build instead of a feature.
RUN cd /src && meson setup b --prefix=/usr --libdir=lib --buildtype=release \
    --auto-features=disabled --prefer-static -Dgpl=true -Dlibmpv=true -Dcplayer=false \
    -Duchardet=enabled -Diconv=enabled -Dzlib=enabled -Dalsa=enabled -Dpulse=enabled \
    -Dgl=enabled -Dplain-gl=enabled -Dx11=enabled -Degl=enabled -Degl-x11=enabled \
    -Dvaapi=enabled -Dvaapi-x11=enabled -Dcuda-hwaccel=enabled -Dcuda-interop=enabled \
    -Dc_link_args=-Wl,-Bsymbolic,--exclude-libs,ALL -Dcpp_link_args=-Wl,-Bsymbolic,--exclude-libs,ALL \
    && nice ninja -C b -j$JOBS && install -Ds b/libmpv.so.2 /result/libmpv.so.2 \
    && ldd /result/libmpv.so.2

FROM scratch
COPY --from=mpv /result/libmpv.so.2 /

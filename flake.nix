{
  description = "Corinzia - music notation editor and CLAP DAW for macOS, Windows and Linux";

  # Pinned to the NixOS stable channel. The channel tarball is used instead of
  # github:NixOS/nixpkgs so the flake also resolves behind proxies that block
  # GitHub archive downloads.
  inputs.nixpkgs.url = "https://channels.nixos.org/nixos-26.11/nixexprs.tar.xz";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAll = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});

      # The one version number: the workspace's, in rust/Cargo.toml.
      version = (builtins.fromTOML (builtins.readFile ./rust/Cargo.toml)).workspace.package.version;

      # What the app (winit + wgpu) loads at runtime.
      guiLibs = pkgs: with pkgs; [ libxkbcommon vulkan-loader wayland libx11 libxcursor libxrandr libxi ];

      # The serif text font of the score (the engraver measures and outlines text with it).
      textFont = pkgs: "${pkgs.dejavu_fonts}/share/fonts/truetype/DejaVuSerif.ttf";
      # LilyPond's text fonts for the engraving comparisons: TeX Gyre
      # Schola, Heros and Cursor (the OpenType stand-ins LilyPond's own font
      # list names for URW's C059 and Nimbus), and none of the host's, the
      # same in the dev shell and the build's sandbox. The tests point the
      # font cache at a writable folder (XDG_CACHE_HOME).
      lilypondFonts = pkgs: pkgs.writeText "lilypond-fonts.conf" ''
        <?xml version="1.0"?>
        <!DOCTYPE fontconfig SYSTEM "urn:fontconfig:fonts.dtd">
        <fontconfig>
          <dir>${pkgs.gyre-fonts}/share/fonts</dir>
          <cachedir prefix="xdg">fontconfig</cachedir>
        </fontconfig>
      '';

      # LilyPond with Corinzia's trace (nix/lilypond-trace.patch): with
      # LILYPOND_TRACE_SPACING set it prints the springs and rods of every
      # column and the force of every candidate line, as its line breaker
      # sees them, for the engraving debugger (docs/ENGRAVING-DEBUG.md).
      # Built on demand: `nix build .#lilypond-trace`.
      lilypondTrace = pkgs: pkgs.lilypond.overrideAttrs (o: {
        pname = "lilypond-trace";
        patches = (o.patches or [ ]) ++ [ ./nix/lilypond-trace.patch ];
        doCheck = false;
      });

      # CHIMERA, the singing voice: a git dependency (our fork, pinned to a
      # commit; see docs/CHIMERA.md). Its source's hash: update with the pin.
      # GatorBass, the electric bass, likewise (its own repository, pinned in
      # rust/corinzia-ensemble/Cargo.toml), and the piano (unsampled-piano's
      # piano-core, pinned there too), and the drum kit (StruckKit).
      chimeraHashes = {
        "chimera-0.2.4" = "sha256-kN3KauHwzku3ZwhG5MzVHfhw9ZjZYzCmSAg5w533+5M=";
        "piano-core-0.2.1" = "sha256-M2JJ9C9huh/Z8VCjfJUocDu4HWvi9Jj7mi4yAn9/1aI=";
        "gatorbass-dsp-0.1.0" = "sha256-XBFAVj3xXCTlumhZOd0S30Q5Vv0cXbnh4SbbcijTMDs=";
        "struckkit-dsp-0.1.0" = "sha256-EpNwPGqsEFyhhuFZ9YT2hQe2nOtrdmju8o+NpDWxmc4=";
      };

      corinzia = pkgs: pkgs.rustPlatform.buildRustPackage {
        pname = "corinzia";
        inherit version;
        src = self;
        cargoRoot = "rust";
        buildAndTestSubdir = "rust";
        cargoLock = { lockFile = ./rust/Cargo.lock; outputHashes = chimeraHashes; };
        # The app, and the built-in instrument as a standalone CLAP bundle.
        cargoBuildFlags = [ "-p" "corinzia-app" "-p" "corinzia-ensemble" ];
        # Every crate's tests. The live PipeWire test is opt-in
        # (CORINZIA_PW=1, see scripts/run_with_pipewire.sh).
        cargoTestFlags = [ "--workspace" ];
        # The tests don't run when the app is built to launch it (`nix run`,
        # `nix build`): they are the separate check below (`nix flake check`,
        # run on every pull request), so a test can't stop anyone launching.
        doCheck = false;
        # bindgenHook: libclang for the PipeWire bindings (pipewire-rs).
        nativeBuildInputs = [ pkgs.pkg-config pkgs.makeWrapper pkgs.rustPlatform.bindgenHook ];
        buildInputs = [ pkgs.sqlite pkgs.pipewire ];
        # The engraver's spacing is checked against LilyPond's.
        nativeCheckInputs = [ pkgs.lilypond ];
        # The engraving tests measure text with the real font.
        preCheck = ''
          export CORINZIA_TEXT_FONT=${textFont pkgs}
          export CORINZIA_LILYPOND_FONTCONFIG=${lilypondFonts pkgs}
          # The app's tests each open whole scores (up to 2.5 GB apiece), so
          # one test thread per core can run the builder out of memory and get
          # the test binary killed. Allow one thread per 3 GB available.
          avail=$(awk '/MemAvailable/ {print int($2 / 3145728)}' /proc/meminfo 2>/dev/null || echo 1)
          threads=$(( avail < NIX_BUILD_CORES ? avail : NIX_BUILD_CORES ))
          threads=$(( threads < 1 ? 1 : threads ))
          echo "test threads: $threads"
          checkFlagsArray+=("--test-threads=$threads")
        '';
        postInstall = ''
          # The built-in instrument as a regular CLAP bundle, for other hosts too.
          mkdir -p $out/lib/clap
          ensemble=$(find $out/lib target -name libcorinzia_ensemble.so | head -n1)
          install -m755 "$ensemble" "$out/lib/clap/Corinzia Ensemble.clap"
          rm -f $out/lib/libcorinzia_ensemble.so
          wrapProgram $out/bin/corinzia \
            --prefix LD_LIBRARY_PATH : ${pkgs.lib.makeLibraryPath (guiLibs pkgs)} \
            --set-default CORINZIA_TEXT_FONT ${textFont pkgs}
        '';
        meta.mainProgram = "corinzia";
        meta.license = pkgs.lib.licenses.agpl3Plus;
      };
      # The AppImage runtime (AppImage/type2-runtime), pinned.
      appimageRuntime = pkgs: pkgs.fetchurl {
        url = "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64";
        hash = "sha256-L8qLRDySUQ8Ug6iD9gBhrQm0a5eLJjHIB82HOkfsJg0=";
      };
      # X11 keyboard handling (libxkbcommon-x11 and what it needs), for
      # systems without it: Ubuntu 20.04's builds (MIT), which ask for no
      # newer C library than glibc 2.17. AppRun uses them (together: the
      # two libxkbcommons only work as a pair) where the system has none.
      xkbDebs = pkgs: map (d: pkgs.fetchurl { url = "http://archive.ubuntu.com/ubuntu/pool/main/${d.path}"; inherit (d) hash; }) [
        { path = "libx/libxkbcommon/libxkbcommon0_0.10.0-1_amd64.deb"; hash = "sha256-twTOF1Hdk4AluIqExAVNTzZlFmHkc+/rPajtOarwWGg="; }
        { path = "libx/libxkbcommon/libxkbcommon-x11-0_0.10.0-1_amd64.deb"; hash = "sha256-kp1eTuiNb187CeI4/65g1mfkycRzGgIQInsJL8V4xqw="; }
        { path = "libx/libxcb/libxcb-xkb1_1.14-2_amd64.deb"; hash = "sha256-MAwgXPYRzhz66J+0kMeu7Cl66gzLguoV2ZQQeKCYguM="; }
      ];

      # A portable build for other distributions: compiled with cargo-zigbuild
      # against glibc 2.31 (Ubuntu 20.04, Debian 11 and newer), SQLite
      # compiled in, and only the system's libpipewire linked. Graphics
      # (Vulkan), Wayland/X11 and the file-dialog portal are loaded from the
      # system at run time, as for any desktop app.
      appimage = pkgs: let
        glibc = "2.31";
        target = "x86_64-unknown-linux-gnu";
      in pkgs.rustPlatform.buildRustPackage {
        pname = "corinzia-appimage";
        inherit version;
        src = self;
        cargoRoot = "rust";
        buildAndTestSubdir = "rust";
        cargoLock = { lockFile = ./rust/Cargo.lock; outputHashes = chimeraHashes; };
        nativeBuildInputs = [ pkgs.pkg-config pkgs.rustPlatform.bindgenHook pkgs.cargo-zigbuild pkgs.zig pkgs.squashfsTools ];
        # Headers and a libpipewire to link against; the system's is used at run time.
        buildInputs = [ pkgs.pipewire ];
        doCheck = false; # the regular package runs the tests
        dontFixup = true; # keep the binary free of /nix/store paths
        buildPhase = ''
          runHook preBuild
          export HOME=$TMPDIR ZIG_GLOBAL_CACHE_DIR=$TMPDIR/zig-cache
          # SQLite built in (the portable feature): nixpkgs' cargo hook asks
          # for the system's through pkg-config, and there is none to link.
          export LIBSQLITE3_SYS_USE_PKG_CONFIG=0
          cd rust
          # libpipewire from Nix refers to a newer glibc than the target's;
          # the system's own libpipewire is the one loaded at run time.
          RUSTFLAGS="-C link-arg=-Wl,--allow-shlib-undefined" \
            cargo zigbuild --offline --release -p corinzia-app --features portable --target ${target}.${glibc}
          zig cc -shared -fPIC -O2 -target x86_64-linux-gnu.${glibc} -Wl,-soname,libpipewire-0.3.so.0 \
            -o libpipewire-0.3.so.0 ../packaging/pipewire-stub.c
          # Every PipeWire function the binary calls must be in the stand-in,
          # or Corinzia cannot start where there is no PipeWire.
          missing=$(comm -23 \
            <(nm -D --undefined-only target/${target}/release/corinzia | awk '{print $2}' | grep -E '^(pw|spa)_' | sort -u) \
            <(nm -D --defined-only libpipewire-0.3.so.0 | awk '{print $3}' | sort -u))
          if [ -n "$missing" ]; then
            echo "packaging/pipewire-stub.c lacks: $missing" >&2
            exit 1
          fi
          cd ..
          runHook postBuild
        '';
        installPhase = ''
          runHook preInstall
          app=$TMPDIR/Corinzia.AppDir
          mkdir -p $app/usr/bin $app/usr/lib/no-pipewire $app/usr/share/corinzia \
            $app/usr/share/applications $app/usr/share/metainfo $app/usr/share/icons/hicolor/scalable/apps
          install -m755 rust/target/${target}/release/corinzia $app/usr/bin/corinzia
          install -m755 rust/libpipewire-0.3.so.0 $app/usr/lib/no-pipewire/
          mkdir -p $TMPDIR/xkb $app/usr/lib/xkb $app/usr/share/corinzia/licenses
          for d in ${pkgs.lib.concatStringsSep " " (xkbDebs pkgs)}; do ${pkgs.dpkg}/bin/dpkg-deb -x $d $TMPDIR/xkb; done
          lib=$TMPDIR/xkb/usr/lib/x86_64-linux-gnu
          install -m755 $lib/libxkbcommon.so.0.0.0 $app/usr/lib/xkb/libxkbcommon.so.0
          install -m755 $lib/libxkbcommon-x11.so.0.0.0 $app/usr/lib/xkb/libxkbcommon-x11.so.0
          install -m755 $lib/libxcb-xkb.so.1.0.0 $app/usr/lib/xkb/libxcb-xkb.so.1
          for p in libxkbcommon0 libxkbcommon-x11-0 libxcb-xkb1; do
            install -m644 $TMPDIR/xkb/usr/share/doc/$p/copyright $app/usr/share/corinzia/licenses/$p.copyright
          done
          install -m644 ${textFont pkgs} $app/usr/share/corinzia/DejaVuSerif.ttf
          install -m644 ${pkgs.dejavu_fonts}/share/fonts/truetype/LICENSE $app/usr/share/corinzia/DejaVu-LICENSE 2>/dev/null || true
          install -m644 assets/fonts/bravura/OFL.txt $app/usr/share/corinzia/Bravura-OFL.txt
          install -m644 assets/fonts/neanes/OFL.txt $app/usr/share/corinzia/Neanes-OFL.txt
          install -m755 packaging/AppRun $app/AppRun
          install -m644 packaging/io.github.githuhl.corinzia.desktop $app/io.github.githuhl.corinzia.desktop
          install -m644 packaging/io.github.githuhl.corinzia.desktop $app/usr/share/applications/
          install -m644 packaging/io.github.githuhl.corinzia.metainfo.xml $app/usr/share/metainfo/
          install -m644 packaging/corinzia.svg $app/corinzia.svg
          install -m644 packaging/corinzia.svg $app/usr/share/icons/hicolor/scalable/apps/
          ln -s corinzia.svg $app/.DirIcon
          mksquashfs $app $TMPDIR/app.squashfs -root-owned -noappend -comp zstd -quiet
          mkdir -p $out
          cat ${appimageRuntime pkgs} $TMPDIR/app.squashfs > $out/Corinzia-x86_64.AppImage
          chmod 755 $out/Corinzia-x86_64.AppImage
          runHook postInstall
        '';
      };
      # Windows (x86-64): a zip with corinzia.exe and its fonts. Built with
      # the official Rust binaries that nixpkgs carries for
      # bootstrapping, the matching official Windows standard library, and
      # nixpkgs' mingw-w64 GCC as linker. Audio through WASAPI.
      windows = pkgs: let
        prebuilt = pkgs.rust.packages.prebuilt;
        mingw = pkgs.pkgsCross.mingwW64;
        target = "x86_64-pc-windows-gnu";
        rustStd = pkgs.fetchurl {
          url = "https://static.rust-lang.org/dist/rust-std-${prebuilt.rustc.version}-${target}.tar.xz";
          # For Rust 1.99.1 (nixpkgs 26.11): update with nixpkgs, as the
          # version above follows it (rust-lang.org publishes the .sha256).
          hash = "sha256-sX47yWL/JLO8R6dQ2Dje/thbKAdGJQ46OtAp5sGindc=";
        };
        # The compiler's own sysroot plus the Windows standard library.
        sysroot = pkgs.runCommand "rust-sysroot-windows" { nativeBuildInputs = [ prebuilt.rustc ]; } ''
          mkdir -p $out/lib/rustlib
          for d in $(rustc --print sysroot)/lib/rustlib/*; do ln -s $d $out/lib/rustlib/; done
          tar -xJf ${rustStd}
          cp -r rust-std-*/rust-std-${target}/lib/rustlib/${target} $out/lib/rustlib/
        '';
        rustPlatform = pkgs.makeRustPlatform { rustc = prebuilt.rustc; cargo = prebuilt.cargo; };
        fonts = "${pkgs.dejavu_fonts}/share/fonts/truetype";
      in rustPlatform.buildRustPackage {
        pname = "corinzia-windows";
        inherit version;
        src = self;
        cargoRoot = "rust";
        buildAndTestSubdir = "rust";
        cargoLock = { lockFile = ./rust/Cargo.lock; outputHashes = chimeraHashes; };
        nativeBuildInputs = [ mingw.stdenv.cc pkgs.zip ];
        doCheck = false; # the Linux package runs the tests
        dontFixup = true;
        buildPhase = ''
          runHook preBuild
          cd rust
          # SQLite built in (the portable feature), not the system's.
          export LIBSQLITE3_SYS_USE_PKG_CONFIG=0
          export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
          export CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar
          # Static C runtime; winpthreads for the standard library.
          export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="--sysroot ${sysroot} -C target-feature=+crt-static -L native=${mingw.windows.pthreads}/lib"
          cargo build --offline --release -p corinzia-app --features portable --target ${target}
          cd ..
          runHook postBuild
        '';
        installPhase = ''
          runHook preInstall
          dir=$TMPDIR/Corinzia
          mkdir -p $dir/fonts $out
          x86_64-w64-mingw32-strip -o $dir/corinzia.exe rust/target/${target}/release/corinzia.exe
          for f in DejaVuSerif DejaVuSerif-Bold DejaVuSans DejaVuSans-Bold; do cp ${fonts}/$f.ttf $dir/fonts/; done
          cp packaging/windows/README.txt $dir/README.txt
          cp assets/fonts/bravura/OFL.txt $dir/fonts/Bravura-OFL.txt
          cp assets/fonts/neanes/OFL.txt $dir/fonts/Neanes-OFL.txt
          (cd $TMPDIR && zip -qr9 $out/Corinzia-x86_64-windows.zip Corinzia)
          runHook postInstall
        '';
      };
    in {
      packages = forAll (pkgs: { default = corinzia pkgs; lilypond-trace = lilypondTrace pkgs; }
        // pkgs.lib.optionalAttrs (pkgs.stdenv.hostPlatform.system == "x86_64-linux") {
          appimage = appimage pkgs;
          windows = windows pkgs;
          # Both downloads in one ./result: `nix build .#release`.
          release = pkgs.symlinkJoin { name = "corinzia-release-${version}"; paths = [ (appimage pkgs) (windows pkgs) ]; };
        });

      devShells = forAll (pkgs: {
        default = pkgs.mkShell {
          nativeBuildInputs = with pkgs; [ cargo rustc clippy rustfmt pkg-config rustPlatform.bindgenHook ];
          buildInputs = with pkgs; [ sqlite pipewire ];
          # xvfb-run + mesa: headless screenshots (scripts/screenshot.sh);
          # wireplumber: the live PipeWire test (scripts/run_with_pipewire.sh);
          # lilypond: the reference for the engraver's spacing tests, and
          # musicxml2ly, an independent check of MusicXML export.
          packages = with pkgs; [ sqlite-interactive xvfb-run mesa wireplumber lilypond ] ++ guiLibs pkgs;
          shellHook = ''
            export CORINZIA_TEXT_FONT=${textFont pkgs}
            export CORINZIA_LILYPOND_FONTCONFIG=${lilypondFonts pkgs}
            # The app (cargo run -p corinzia-app) dlopens these.
            export LD_LIBRARY_PATH=${pkgs.lib.makeLibraryPath (guiLibs pkgs)}''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}
            # Software Vulkan (Mesa lavapipe) for headless runs: scripts/screenshot.sh
            export CORINZIA_LAVAPIPE_ICD=${pkgs.mesa}/share/vulkan/icd.d/lvp_icd.x86_64.json
          '';
        };
      });

      apps = forAll (pkgs: {
        default = { type = "app"; program = "${self.packages.${pkgs.stdenv.hostPlatform.system}.default}/bin/corinzia"; };
      });

      # Every crate's tests, through nix: `nix flake check` (or
      # `nix build .#checks.x86_64-linux.tests`). CI runs this on pull requests.
      checks = forAll (pkgs: {
        tests = (corinzia pkgs).overrideAttrs (_: { pname = "corinzia-tests"; doCheck = true; });
      });
    };
}

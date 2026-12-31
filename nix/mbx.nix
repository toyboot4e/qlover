# The release binaries of https://github.com/jdx/mr-boxington, as building it takes over 10 minutes.
{
  lib,
  stdenvNoCC,
  fetchurl,
  makeWrapper,
}:

let
  binaries = {
    aarch64-darwin = {
      target = "aarch64-apple-darwin";
      hash = "sha256-QXp3y8BK2fEOskgh0ajw3OCSsJOIDEt5LYKkJIV1tGA=";
    };
    aarch64-linux = {
      target = "aarch64-unknown-linux-musl";
      hash = "sha256-XtvQ0LI3ECPRDUrnZ3XrWjm3FDOnmCKhi/lNvIn/ekA=";
    };
    x86_64-linux = {
      target = "x86_64-unknown-linux-musl";
      hash = "sha256-ySxXTHiKSMDXMiuU8eI3nR2OpHtYtd/G6rSpKyTNBSE=";
    };
  };
  binary = binaries.${stdenvNoCC.hostPlatform.system};
in
stdenvNoCC.mkDerivation (finalAttrs: {
  pname = "mbx";
  version = "2.7.1";

  src = fetchurl {
    url = "https://github.com/jdx/mr-boxington/releases/download/v${finalAttrs.version}/mbx-${binary.target}.tar.gz";
    inherit (binary) hash;
  };
  sourceRoot = ".";

  nativeBuildInputs = [ makeWrapper ];
  dontStrip = true;

  # The `cargo` that runs `mbx` is apart from `bin`, as in the flake of mbx.
  installPhase = ''
    runHook preInstall
    install -Dm755 "$(find . -name mbx -type f)" "$out/bin/mbx"
    makeWrapper "$out/bin/mbx" "$out/libexec/mbx/cargo" \
      --set MBX_CARGO_SHIM_MODE 1 \
      --set MBX_CARGO_SHIM_PATH "$out/libexec/mbx/cargo"
    runHook postInstall
  '';

  doInstallCheck = true;
  installCheckPhase = ''"$out/bin/mbx" --version'';

  meta = {
    description = "Build cache for Rust projects";
    homepage = "https://github.com/jdx/mr-boxington";
    license = lib.licenses.mit;
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
    platforms = lib.attrNames binaries;
    mainProgram = "mbx";
  };
})

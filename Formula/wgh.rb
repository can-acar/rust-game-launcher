class Wgh < Formula
  desc "Run Windows games on macOS Apple Silicon by orchestrating Wine + DXVK/DXMT"
  homepage "https://github.com/your-org/windows-game-helper"
  version "0.1.0"
  url "https://github.com/your-org/windows-game-helper/releases/download/v0.1.0/wgh-v0.1.0-macos-aarch64.tar.gz"
  sha256 "REPLACE_WITH_RELEASE_SHA256"
  license "MIT"

  depends_on :macos
  depends_on arch: :arm64

  def install
    bin.install "wgh"
    bin.install "wgh-gui"
  end

  test do
    system "#{bin}/wgh", "--version"
  end
end

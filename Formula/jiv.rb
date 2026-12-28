# AIDEV-NOTE: This repository is its own Homebrew tap, so this file has to stay in Formula/ on main.
# The release workflow sets the url and sha256 with packaging/formula.sh; do not change them by hand.
class Jiv < Formula
  desc "Keyboard-driven image viewer and non-destructive editor"
  homepage "https://github.com/linsomniac/jiv"
  url "https://github.com/linsomniac/jiv/releases/download/v0.9.0/jiv-0.9.0-macos-universal.tar.gz"
  sha256 "254cff60cd13302108432ff9f48ce334f0809fc78df381f61bcb4af01b152441"
  license "CC0-1.0"

  depends_on :macos

  def install
    bin.install "jiv"
  end

  test do
    assert_equal "jiv #{version}", shell_output("#{bin}/jiv --version").strip
  end
end

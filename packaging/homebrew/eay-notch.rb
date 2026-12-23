# Rendered by .github/workflows/release.yml into nannndev/homebrew-tap/Casks/eay-notch.rb.
cask "eay-notch" do
  version "@VERSION@"
  sha256 "@SHA256@"

  url "https://github.com/Eay-Core/eay-notch/releases/download/v#{version}/eay-notch-v#{version}-macos-arm64.zip"
  name "eay-notch"
  desc "Notch panel for AI agents, AirDrop and clipboard history"
  homepage "https://github.com/Eay-Core/eay-notch"

  depends_on arch: :arm64
  depends_on macos: ">= :ventura"

  app "eay-notch.app"

  uninstall quit: "com.eaycorp.eay-notch"

  zap trash: "~/.config/eay-notch"

  caveats "Agents need the gateway: brew install nannndev/tap/eay-gateway"
end

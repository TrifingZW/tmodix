# 自签名 TLS 证书

`config.toml` 的 `[server.tls]` 默认指向本目录下的 `tmodix.crt` 与 `tmodix.key`。
仅用于本地开发或测试，生产环境请替换为受信任 CA 签发的证书。

使用 OpenSSL 生成自签名证书（在仓库根目录执行）：

```sh
openssl req -x509 -newkey rsa:2048 -sha256 -days 365 -nodes \
  -keyout self_signed_certs/tmodix.key \
  -out self_signed_certs/tmodix.crt \
  -subj "/CN=localhost" \
  -addext "subjectAltName=DNS:localhost,IP:127.0.0.1"
```

- 私钥 `*.key` 已被 `.gitignore` 忽略，请勿提交。
- 文件生成后在 `config.toml` 中设置 `[server.tls].enabled = true` 并重启服务。

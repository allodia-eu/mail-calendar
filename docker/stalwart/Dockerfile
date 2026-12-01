# The harness image: Stalwart, plus Stalwart's own CLI, which the entrypoint configures it with.
#
# Both pinned by multi-arch index digest (linux/amd64 + linux/arm64). Bump deliberately: re-resolve
# the digest (`docker buildx imagetools inspect <image>:<tag>`, the top-level `Digest:`) and update
# the version in the tag. The CLI is a static binary, so it runs in the server's image as copied.
#
# The two move together (renovate.json): the CLI reads the server's own schema, and one too old to
# parse it fails before the entrypoint has bootstrapped anything.
FROM ghcr.io/stalwartlabs/cli:2.0.1@sha256:4380a49b2bcd46094b8e2aa022d9ed94dc36b9dee004d74e9fb94d0668d7360b AS cli

FROM stalwartlabs/stalwart:v1.2.1@sha256:ed3153af935f0125ed0424b2a6d7d5891915a9249189dda76860a27f906b64ea

COPY --from=cli /usr/local/bin/stalwart-cli /usr/local/bin/stalwart-cli

# Where the sign-in server mints its HTTPS front's certificate (entrypoint.sh). It exists in the
# image, owned by the server's user, because a named volume first mounted here copies that
# ownership; one mounted at a path the image lacks is root's, and the server cannot write to it.
USER root
RUN mkdir -p /harness/front-tls && chown stalwart:stalwart /harness/front-tls
USER stalwart

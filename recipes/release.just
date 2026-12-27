# Release a new version: just release patch|minor|major
# Audits first: the release workflow does too, but only after the tag is pushed.
_release bump:
  cargo audit
  cargo release --execute {{bump}}

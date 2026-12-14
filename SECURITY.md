# Security Policy

## Project status

Shahin is experimental and under active development. Its compiler, ownership model, runtime, and security guarantees are **not production-ready**. Do not deploy it in safety-critical or security-sensitive production environments.

## Reporting a vulnerability

Do not publish exploit details in a public issue or discussion.

Until a dedicated security contact is published, report suspected vulnerabilities through a private channel to the repository maintainers or use GitHub's private vulnerability reporting feature if it is enabled for this repository.

Please include:
- affected revision or commit;
- affected component and platform;
- a concise impact description;
- a minimal reproduction, where safe to provide;
- any known workaround.

Please avoid including secrets, personal data, or third-party data in reports.

## Scope

Reports involving parsing, code generation, ownership analysis, memory safety, unsafe code, FFI/ABI boundaries, build integrity, dependency supply chain, or compiler output are in scope.

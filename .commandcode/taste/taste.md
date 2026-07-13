# workflow
- Follow Loop Engineering cycle autonomously: read STATE.md → RED (tests) → GREEN (implement) → REFACTOR (clippy clean) → VERIFY (full test suite) → update STATE.md → git commit → git push → repeat for next feature. Confidence: 0.85
- Use TDD (tests first, then implementation) for all features. Confidence: 0.85
- Gate all feature completion on cargo test --workspace passing and clippy -D warnings clean. Confidence: 0.85
- Update docs/STATE.md after each version completion, marking completed features with ✅ and tracking the run log. Confidence: 0.80

# design
- Prefer essential, useful features over bloat — make it feature-rich but only include what provides real utility. Confidence: 0.82

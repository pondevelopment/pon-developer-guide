---
id: sonarcloud-javascript-profile
title: SonarCloud JavaScript quality profile
summary: Review this summary of the Pon JavaScript SonarCloud profile, especially its highest-severity and configured rules.
type: standard
languages: [javascript]
use_cases: [code-quality]
products: [all]
status: active
---

# Pon JavaScript SonarCloud quality profile

This generated summary is derived from the `Pon JavaScript` profile in `sonarcloud_quality_profile_javascript.xml`. The source contains rule keys and priorities but does not include human-readable rule titles.

Total rules: **224**.

## Rules by priority

| Priority | Count |
| --- | ---: |
| BLOCKER | 26 |
| CRITICAL | 45 |
| INFO | 1 |
| MAJOR | 102 |
| MINOR | 50 |

## Blocker and critical rules

- **S1143** (CRITICAL)
- **S1186** (CRITICAL)
- **S1219** (BLOCKER)
- **S128** (BLOCKER)
- **S1314** (BLOCKER)
- **S1523** (CRITICAL)
- **S1527** (BLOCKER)
- **S1821** (CRITICAL)
- **S1994** (CRITICAL)
- **S2068** (BLOCKER) — `credentialWords=password, pwd, passwd`
- **S2189** (BLOCKER)
- **S2245** (CRITICAL)
- **S2310** (CRITICAL)
- **S2598** (CRITICAL)
- **S2699** (BLOCKER)
- **S2703** (BLOCKER)
- **S2755** (BLOCKER)
- **S2819** (CRITICAL)
- **S2871** (CRITICAL)
- **S2970** (BLOCKER)
- **S3504** (CRITICAL)
- **S3516** (BLOCKER)
- **S3525** (CRITICAL)
- **S3735** (CRITICAL)
- **S3776** (CRITICAL) — `threshold=15`
- **S3785** (CRITICAL)
- **S3796** (BLOCKER)
- **S3812** (CRITICAL)
- **S3834** (CRITICAL)
- **S3854** (CRITICAL)
- **S3972** (CRITICAL)
- **S3973** (CRITICAL)
- **S4123** (CRITICAL)
- **S4125** (CRITICAL)
- **S4275** (CRITICAL)
- **S4423** (CRITICAL)
- **S4426** (CRITICAL)
- **S4502** (CRITICAL)
- **S4524** (CRITICAL)
- **S4790** (CRITICAL)
- **S4830** (CRITICAL)
- **S5042** (CRITICAL)
- **S5332** (CRITICAL)
- **S5443** (CRITICAL)
- **S5527** (CRITICAL)
- **S5542** (CRITICAL)
- **S5547** (CRITICAL)
- **S5659** (CRITICAL)
- **S5852** (CRITICAL)
- **S5856** (CRITICAL)
- **S5876** (CRITICAL)
- **S6079** (CRITICAL)
- **S6249** (CRITICAL)
- **S6265** (BLOCKER)
- **S6268** (BLOCKER)
- **S6281** (CRITICAL)
- **S6299** (BLOCKER)
- **S888** (CRITICAL)
- **S930** (CRITICAL)
- **S2076** (BLOCKER)
- **S2083** (BLOCKER)
- **S2631** (CRITICAL)
- **S3649** (BLOCKER)
- **S5131** (BLOCKER)
- **S5146** (BLOCKER)
- **S5147** (BLOCKER)
- **S5334** (BLOCKER)
- **S5696** (BLOCKER)
- **S6096** (BLOCKER)
- **S6105** (BLOCKER)
- **S6287** (BLOCKER)

## Rules with custom parameters

- **S101** (MINOR) — `format=^[A-Z][a-zA-Z0-9]*$`
- **S107** (MAJOR) — `maximumFunctionParameters=7`
- **S1479** (MAJOR) — `maximum=30`
- **S2068** (BLOCKER) — `credentialWords=password, pwd, passwd`
- **S2999** (MAJOR) — `considerJSDoc=false`
- **S3776** (CRITICAL) — `threshold=15`
- **S5604** (MAJOR) — `permissions=geolocation`
- **S5693** (MAJOR) — `fileUploadSizeLimit=8000000`, `standardSizeLimit=2000000`
- **S5843** (MAJOR) — `maxComplexity=20`

Profile language: `js`.

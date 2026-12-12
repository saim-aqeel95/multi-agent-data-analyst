# Project Memory Document

## Project Overview
- **Project Name**: AI Data Analyst
- **Purpose**: To provide an AI-driven analysis tool that generates reports and executes SQL queries using LLM (Large Language Model) providers.
- **Main Functionality**: Generates PDF reports based on analysis and interacts with various LLM providers for text generation.

### Tech Stack
- **Languages**: Rust
- **Frameworks/Libraries**:
  - `anyhow` (version: latest)
  - `async_trait` (version: latest)
  - `serde` (version: latest)
  - `reqwest` (version: latest)
  - `dotenvy` (version: latest)

### Architecture Pattern
- **Pattern**: Modular architecture with a focus on abstraction for LLM interactions.

## Codebase Structure
```
/Users/saim95/Desktop/personal/ai/ai-data-analyst/
├── src/
│   ├── report/
│   │   └── mod.rs          # Generates PDF reports
│   └── llm/
│       └── mod.rs          # LLM provider abstraction
└── memory.md               # Project memory document
```

### Key Files and Their Responsibilities
- **src/report/mod.rs**: Handles the generation of PDF reports based on analysis results.
- **src/llm/mod.rs**: Implements the LLM provider abstraction, allowing interaction with various LLM services.

### Entry Points and Main Execution Flow
- The main entry point is not explicitly defined in the provided files but is typically located in `main.rs` (not shown). The flow involves initializing the application, loading configurations, and invoking report generation or LLM interactions.

## Current Session Context
- **Discussion Summary**: We discussed the structure of the project, the purpose of various files, and the need for a comprehensive memory document.
- **Decisions Made**: To create a detailed memory document to serve as a knowledge base.
- **Problems Encountered**: Clarification on changes made to files and ensuring accurate documentation.
- **Solutions Implemented**: Updated the memory document to reflect the current state of the project.

## Technical Decisions & Patterns
- **Design Patterns Used**: 
  - **Trait-based abstraction** for LLM interactions.
- **Naming Conventions**: 
  - Consistent use of camel case for struct and method names.
- **Error Handling Approach**: 
  - Utilizes `anyhow` for context-aware error handling.
- **State Management Strategy**: 
  - Not applicable in the current context.

## Dependencies & Integrations
- **External APIs and Services**: 
  - OpenAI API for LLM interactions.
- **Database Schemas or Data Models**: 
  - Not defined in the current context.
- **Third-party Integrations**: 
  - Integration with `reqwest` for HTTP requests.

## Development Workflow
- **Build/Run Commands**: 
  - Use `cargo build` and `cargo run` for building and running the application.
- **Testing Approach**: 
  - Not explicitly defined; consider using Rust's built-in testing framework.
- **Environment Setup Requirements**: 
  - Ensure `.env` file is configured with necessary API keys.

## TODOs & Known Issues
- **Pending Features or Improvements**: 
  - Implement additional LLM providers.
- **Technical Debt Items**: 
  - Refactor code for better modularity.
- **Known Bugs or Limitations**: 
  - None reported at this time.

## Codebase Overview
This project is an AI Data Analyst application that utilizes LLM (Large Language Model) providers for generating reports and executing SQL queries. The main components include:

### Directory Structure
- **src/**: Contains the main source code.
  - **report/**: Responsible for generating PDF reports based on analysis, including text and tables.
    - **mod.rs**: Main module for report generation.
  - **llm/**: Provides an abstraction layer for interacting with various LLM providers.
    - **mod.rs**: Main module for LLM client implementation.

### LLM Provider Abstraction (`src/llm/mod.rs`)
This module defines the `Llm` trait and the `OpenAiClient` struct for interacting with OpenAI-compatible endpoints.

#### Key Components:
- **Llm Trait**: Defines the `complete` method for generating completions based on system and user prompts.
- **OpenAiClient Struct**: 
  - **Fields**: 
    - `client`: HTTP client for making requests.
    - `base_url`: Base URL for the API.
    - `api_key`: API key for authentication.
    - `model`: Model to be used for completions.
  - **Methods**:
    - `new`: Constructs a new `OpenAiClient`, loading the API key from environment variables if not provided.
    - `complete`: Asynchronously generates a completion based on the provided system and user prompts.

#### Utility Functions:
- **extract_sql**: Extracts SQL code from a fenced code block in the provided text.
- **extract_json**: Extracts JSON code from a fenced code block in the provided text.

## Changes Made
- Added details about the `mod.rs` file for LLM provider abstraction, including its structure and functionality.

## Guidelines for Future Changes
- Document all changes made to files.
- Use comments to indicate unchanged code regions.
- Keep the documentation concise and relevant to the project.

// T2.2: ICE Error Codes
// Central registry of Internal Compiler Error codes
// Each ICE gets a unique ID for tracking and reporting

/// ICE Error Code Registry
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IceCode {
    // Lexer Stage (ICE0001-ICE0099)
    UnexpectedToken = 1,
    InvalidUtf8Sequence = 2,
    LexerStateCorruption = 3,

    // Parser Stage (ICE0100-ICE0199)
    UnexpectedAstNode = 100,
    ParserStackOverflow = 101,
    GrammarInvariantViolation = 102,

    // Semantic Analysis Stage (ICE0200-ICE0299)
    UnexpectedTypeId = 200,
    TypeInferenceFailure = 201,
    NameResolutionFailure = 202,
    BorrowCheckerInvariant = 203,

    // MIR Stage (ICE0300-ICE0399)
    MirGenerationFailure = 300,
    InvalidMirNode = 301,
    ControlFlowInvariant = 302,

    // LLVM Stage (ICE0400-ICE0499)
    LlvmGenerationFailure = 400,
    InvalidLlvmIr = 401,
    BackendInvariant = 402,

    // Arena/Intern Stage (ICE0500-ICE0599)
    ArenaCorruption = 500,
    InternCollision = 501,
    IdOverflow = 502,

    // General/Unknown (ICE9900-ICE9999)
    UnknownInvariant = 9900,
    NotImplemented = 9901,
    UnreachableCode = 9902,
}

impl IceCode {
    /// Get the numeric code
    pub fn as_u16(self) -> u16 {
        self as u16
    }

    /// Get the formatted code string (e.g., "ICE0001")
    pub fn as_str(self) -> String {
        format!("ICE{:04}", self.as_u16())
    }

    /// Get the stage name for this code
    pub fn stage(self) -> &'static str {
        match self {
            // Lexer
            IceCode::UnexpectedToken
            | IceCode::InvalidUtf8Sequence
            | IceCode::LexerStateCorruption => "Lexer",

            // Parser
            IceCode::UnexpectedAstNode
            | IceCode::ParserStackOverflow
            | IceCode::GrammarInvariantViolation => "Parser",

            // Semantic
            IceCode::UnexpectedTypeId
            | IceCode::TypeInferenceFailure
            | IceCode::NameResolutionFailure
            | IceCode::BorrowCheckerInvariant => "Semantic Analysis",

            // MIR
            IceCode::MirGenerationFailure
            | IceCode::InvalidMirNode
            | IceCode::ControlFlowInvariant => "MIR",

            // LLVM
            IceCode::LlvmGenerationFailure | IceCode::InvalidLlvmIr | IceCode::BackendInvariant => {
                "LLVM"
            }

            // Arena
            IceCode::ArenaCorruption | IceCode::InternCollision | IceCode::IdOverflow => {
                "Arena/Intern"
            }

            // General
            IceCode::UnknownInvariant | IceCode::NotImplemented | IceCode::UnreachableCode => {
                "General"
            }
        }
    }

    /// Get a default description for this code
    pub fn description(self) -> &'static str {
        match self {
            IceCode::UnexpectedToken => "Unexpected token encountered during lexing",
            IceCode::InvalidUtf8Sequence => "Invalid UTF-8 sequence in source",
            IceCode::LexerStateCorruption => "Lexer internal state corruption",

            IceCode::UnexpectedAstNode => "Unexpected AST node during parsing",
            IceCode::ParserStackOverflow => "Parser stack overflow",
            IceCode::GrammarInvariantViolation => "Grammar invariant violation",

            IceCode::UnexpectedTypeId => "Unexpected TypeId encountered",
            IceCode::TypeInferenceFailure => "Type inference failed",
            IceCode::NameResolutionFailure => "Name resolution failed",
            IceCode::BorrowCheckerInvariant => "Borrow checker invariant violation",

            IceCode::MirGenerationFailure => "MIR generation failed",
            IceCode::InvalidMirNode => "Invalid MIR node",
            IceCode::ControlFlowInvariant => "Control flow invariant violation",

            IceCode::LlvmGenerationFailure => "LLVM IR generation failed",
            IceCode::InvalidLlvmIr => "Invalid LLVM IR generated",
            IceCode::BackendInvariant => "Backend invariant violation",

            IceCode::ArenaCorruption => "Arena memory corruption",
            IceCode::InternCollision => "String interning collision",
            IceCode::IdOverflow => "ID space overflow",

            IceCode::UnknownInvariant => "Unknown invariant violation",
            IceCode::NotImplemented => "Feature not implemented",
            IceCode::UnreachableCode => "Reached unreachable code",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ice_code_formatting() {
        assert_eq!(IceCode::UnexpectedToken.as_str(), "ICE0001");
        assert_eq!(IceCode::UnexpectedTypeId.as_str(), "ICE0200");
        assert_eq!(IceCode::UnknownInvariant.as_str(), "ICE9900");
    }

    #[test]
    fn test_ice_code_stage() {
        assert_eq!(IceCode::UnexpectedToken.stage(), "Lexer");
        assert_eq!(IceCode::UnexpectedAstNode.stage(), "Parser");
        assert_eq!(IceCode::UnexpectedTypeId.stage(), "Semantic Analysis");
    }

    #[test]
    fn test_ice_code_description() {
        assert!(!IceCode::UnexpectedToken.description().is_empty());
        assert!(!IceCode::UnexpectedTypeId.description().is_empty());
    }
}

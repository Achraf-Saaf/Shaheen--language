#[derive(Debug, PartialEq, Clone)]
pub enum Token {
    // الكلمات المفتاحية (Keywords)
    Function, // دالة، وظيفة
    Unsafe,   // غير_امن، مباشر
    Var,      // متغير
    Print,    // اطبع، إطبع
    If,       //اذا، إذا
    Else,     // والا، وإلا
    Return,   // ارجع، إرجع
    While,    //بينما
    Repeat,   // كرر
    True,     // صحيح
    False,    // خطأ
    And,      // و
    Or,       // أو
    Not,      // ليس
    Extern,   // خارجي
    Input,    // ادخل
    For,      // لكل
    From,     // من
    To,       // الى
    Struct,   // هيكل
    Enum,     // نوع
    Match,    // طابق
    Impl,     // implements - تنفيذ دوال هيكل
    Slice,    // slicing indicator for arrays
    Try,      // try - جرب
    Catch,    // catch - التقط
    Throw,    // throw - رمّ
    As,       // as - كـ (لنوع الإرجاع)
    AsUnsafe, // as_unsafe - كـ_غير_آمن
    Const,    // ثابت
    Async,    // تزامني / تزامن
    Await,    // انتظر
    Trait,    // صفة / واجهة
    TypeAlias,// صنف
    Public,   // عام
    Import,   // استورد

    // الرموز (Symbols)
    LBrace, // {
    RBrace, // }
    LParen, // (
    RParen, // )
    LBracket, // [
    RBracket, // ]
    Assign, // =
    Comma,  // ,
    Plus,     // +
    Minus,    // -
    Asterisk, // *
    Slash,    // /
    Modulo,   // %
    Ampersand, // &
    Pipe,      // |
    Caret,     // ^
    Tilde,     // ~
    Shl,       // <<
    Shr,       // >>
    Lt,       // <
    Gt,       // >
    Eq,       // ==
    NotEq,    // !=
    LtEq,     // <=
    GtEq,     // >=
    Bang,     // !
    Dot,      // .
    FatArrow, // => (for match expressions)
    Arrow,    // -> (for return types)

    // المتغيرات والقيم
    Identifier(String),
    StringLiteral(String),
    Number(i64),
    Float(f64),

    // أخرى
    EOF,
    Illegal(char),
}

impl Token {
    pub fn into_string(self) -> String {
        match self {
            Token::Function => "داله".to_string(),
            Token::Unsafe => "غير_امن".to_string(),
            Token::Var => "متغير".to_string(),
            Token::Print => "اطبع".to_string(),
            Token::If => "اذا".to_string(),
            Token::Else => "والا".to_string(),
            Token::Return => "ارجع".to_string(),
            Token::While => "بينما".to_string(),
            Token::Repeat => "كرر".to_string(),
            Token::True => "صحيح".to_string(),
            Token::False => "خطا".to_string(),
            Token::And => "و".to_string(),
            Token::Or => "او".to_string(),
            Token::Not => "ليس".to_string(),
            Token::Extern => "خارجي".to_string(),
            Token::Input => "ادخل".to_string(),
            Token::For => "لكل".to_string(),
            Token::From => "من".to_string(),
            Token::To => "الي".to_string(),
            Token::Struct => "هيكل".to_string(),
            Token::Enum => "نوع".to_string(),
            Token::Match => "طابق".to_string(),
            Token::Impl => "implements".to_string(),
            Token::Slice => ":".to_string(),
            Token::Try => "جرب".to_string(),
            Token::Catch => "التقط".to_string(),
            Token::Throw => "رمّ".to_string(),
            Token::As => "كـ".to_string(),
            Token::AsUnsafe => "كـ_غير_آمن".to_string(),
            Token::Const => "ثابت".to_string(),
            Token::Async => "تزامني".to_string(),
            Token::Await => "انتظر".to_string(),
            Token::Trait => "صفة".to_string(),
            Token::TypeAlias => "صنف".to_string(),
            Token::Public => "عام".to_string(),
            Token::Import => "استورد".to_string(),
            Token::LBrace => "{".to_string(),
            Token::RBrace => "}".to_string(),
            Token::LParen => "(".to_string(),
            Token::RParen => ")".to_string(),
            Token::LBracket => "[".to_string(),
            Token::RBracket => "]".to_string(),
            Token::Assign => "=".to_string(),
            Token::Comma => ",".to_string(),
            Token::Plus => "+".to_string(),
            Token::Minus => "-".to_string(),
            Token::Asterisk => "*".to_string(),
            Token::Slash => "/".to_string(),
            Token::Modulo => "%".to_string(),
            Token::Ampersand => "&".to_string(),
            Token::Pipe => "|".to_string(),
            Token::Caret => "^".to_string(),
            Token::Tilde => "~".to_string(),
            Token::Shl => "<<".to_string(),
            Token::Shr => ">>".to_string(),
            Token::Lt => "<".to_string(),
            Token::Gt => ">".to_string(),
            Token::Eq => "==".to_string(),
            Token::NotEq => "!=".to_string(),
            Token::LtEq => "<=".to_string(),
            Token::GtEq => ">=".to_string(),
            Token::Bang => "!".to_string(),
            Token::Dot => ".".to_string(),
            Token::FatArrow => "=>".to_string(),
            Token::Arrow => "->".to_string(),
            Token::Identifier(s) => s,
            Token::StringLiteral(s) => s,
            Token::Number(n) => n.to_string(),
            Token::Float(f) => f.to_string(),
            Token::EOF => "".to_string(),
            Token::Illegal(c) => c.to_string(),
        }
    }
}

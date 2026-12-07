//! Cálculo do AppID de um atalho não-Steam.
//!
//! O Steam não grava um appid "de verdade" para atalhos não-Steam: ele deriva o valor de um
//! CRC-32 dos dados da entrada. O nome dos arquivos em `config/grid/` também deriva desse
//! valor, então um erro aqui quebra silenciosamente a ligação entre atalho e arte.
//!
//! **Este módulo é deliberadamente cheio de candidatos**: a Etapa 0 tem que descobrir qual
//! fórmula o cliente realmente usa comparando com um atalho criado à mão. Nada aqui deve ser
//! tratado como definitivo antes disso.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppIdCandidate {
    pub label: &'static str,
    /// Valor como `u32`, que é a forma usada nos nomes de arquivo.
    pub value: u32,
}

impl AppIdCandidate {
    /// Valor como aparece no campo `appid` do `shortcuts.vdf` (int32 assinado).
    pub fn as_i32(self) -> i32 {
        self.value as i32
    }
}

/// AppIDs de atalhos não-Steam têm o bit mais significativo ligado, o que os torna negativos
/// quando lidos como int32. Nem toda fórmula candidata aplica isso.
const HIGH_BIT: u32 = 0x8000_0000;

pub fn crc32(input: &str) -> u32 {
    crc32fast::hash(input.as_bytes())
}

/// Remove as aspas que o Steam costuma colocar em volta de `Exe` e `StartDir`.
pub fn strip_quotes(value: &str) -> &str {
    let trimmed = value.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    }
}

pub fn has_quotes(value: &str) -> bool {
    strip_quotes(value).len() != value.trim().len()
}

/// AppID que o OffShelf grava em atalhos que ele mesmo cria.
///
/// O gerador do Steam não é reproduzível (D5), mas o cliente preserva o valor gravado (D6).
/// Usamos `crc32(exe_minusculo + nome)` com o bit mais alto ligado: sempre negativo (como o Steam
/// grava) e impossível de colidir com um appid real da loja. O mesmo número, na forma não
/// assinada, nomeia os arquivos de arte em `config/grid/`.
pub fn generate(exe_raw: &str, name: &str) -> u32 {
    let exe = strip_quotes(exe_raw).to_lowercase();
    crc32(&format!("{exe}{}", name.trim())) | HIGH_BIT
}

/// Todas as variantes plausíveis para `(exe, nome)`, para comparação empírica.
pub fn candidates(exe_raw: &str, name_raw: &str) -> Vec<AppIdCandidate> {
    let exe = strip_quotes(exe_raw);
    let exe_lower = exe.to_lowercase();
    let name = name_raw.trim();

    let plain = crc32(&format!("{exe_lower}{name}"));
    let raw_case = crc32(&format!("{exe}{name}"));
    let name_first = crc32(&format!("{name}{exe_lower}"));

    vec![
        AppIdCandidate {
            label: "crc32(exe_minusculo + nome)",
            value: plain,
        },
        AppIdCandidate {
            label: "crc32(exe_minusculo + nome) | 0x80000000",
            value: plain | HIGH_BIT,
        },
        AppIdCandidate {
            label: "crc32(exe + nome)",
            value: raw_case,
        },
        AppIdCandidate {
            label: "crc32(exe + nome) | 0x80000000",
            value: raw_case | HIGH_BIT,
        },
        AppIdCandidate {
            label: "crc32(nome + exe_minusculo)",
            value: name_first,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remove_aspas_do_exe() {
        assert_eq!(strip_quotes("\"/jogos/game.sh\""), "/jogos/game.sh");
        assert_eq!(strip_quotes("/jogos/game.sh"), "/jogos/game.sh");
        assert!(has_quotes("\"/jogos/game.sh\""));
        assert!(!has_quotes("/jogos/game.sh"));
    }

    #[test]
    fn crc32_de_string_conhecida() {
        // Valor de referência do CRC-32 (IEEE 802.3).
        assert_eq!(crc32("123456789"), 0xCBF4_3926);
    }

    #[test]
    fn candidatos_cobrem_as_duas_caixas() {
        let list = candidates("\"/jogos/Game.sh\"", "Jogo");
        let plain = crc32("/jogos/game.shJogo");
        assert!(list.iter().any(|c| c.value == plain));
        assert!(list.iter().any(|c| c.value == (plain | HIGH_BIT)));
        assert_eq!(list.len(), 5);
    }
}

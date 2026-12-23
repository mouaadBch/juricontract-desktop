//! What must stay readable in a masked contract. The model sometimes takes an ordinary contract word
//! ("LE MANDANT", "الزبون", "Société"), a law or an amount for personal data. Hiding those protects
//! nobody, and makes the contract impossible to analyse.

use crate::moroccan_rules::Found;
use newmean_pii::Label;
use regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// A "name" made only of these words is not a name. One word that is not here is enough to hide the
/// whole value, so a company called "Garantie Atlas" stays hidden.
static WORDS: LazyLock<HashSet<String>> = LazyLock::new(|| {
    [FRENCH, ENGLISH, ARABIC]
        .into_iter()
        .flat_map(str::split_whitespace)
        .chain(cities().flat_map(str::split_whitespace))
        .map(plain)
        .collect()
});

const FRENCH: &str = "
    a au aux avec ce ces d de des dont du en et etc l la le les leur ou par pas pour qu que qui s
    sa ses son sous sur un une
    acheteur acheteuse acquéreur agence agent associé associés assuré assurée assureur bailleur bailleresse
    bénéficiaire caution cédant cessionnaire client cliente commettant créancier débiteur donataire donateur
    emprunteur entrepreneur employeur employé gérant gérante héritiers indivisaires locataire mandant
    mandataire mandante notaire partie parties preneur prestataire prêteur promoteur propriétaire salarié
    salariée soussigné soussignés sous-traitant vendeur venderesse monsieur madame mademoiselle maître
    directeur directrice
    premier première second seconde deuxième autre part
    acte annexe annexes article articles avenant bail cession clause clauses condition conditions
    contrat contrats convention conventions déclaration déclarations dispositions donation durée évaluation
    évaluations exposé généralités mandat objet préambule procuration signature titre vente
    acompte annuel annuelle avance capital charges commission dépôt dh dhs dirham dirhams euro euros ferme
    frais garantie garanties honoraires indemnité loyer loyers mad mensuel mensuelle montant nette paiement
    prime prix résultat salaire taxe taxes total tva valeur mille cent million millions
    assurance avantages bâtiment bureau bureaux bris bénéfices caractère catastrophiques chômage concurrence
    confidentialité congés données dommages domicile droit droits dégâts élection eaux eau exclusion
    exclusions exclusivité exploitation explosion force franchise fuites glaces habitation incendie
    jouissance litiges maladie majeure matériels multirisque non obligations perte pertes personnel
    personnelle personnels propriété recherche rémunération renonciation résiliation responsabilité
    risques secret sociaux sociale sinistre sinistres transmissible travail vol
    anonyme limitée société sociétés s.a.r.l sarl sas snc lrar rc doc art
    administration bulletin caisse civile code commerce conseil conservation cour appel cassation dahir
    décret foncière gouvernement gouverneur instance justice loi maroc marocain marocaine ministère
    ministre nationale national officiel président procureur roi royaume sécurité tribunal tribunaux
    al-maghrib bank maghrib cnss cimr amo cnops ancfcc ompic cndp dgi adala cin cnie ice rib tél fax email e-mail
    avenue rue boulevard ville commune province ex
    janvier février mars avril mai juin juillet août septembre octobre novembre décembre
    lundi mardi mercredi jeudi vendredi samedi dimanche";

const ENGLISH: &str = "
    and the of other hand on one party first company employee employer contract agreement
    annex appendix compensation benefits administrative situation non-competition
    non-concurrence confidentiality termination duration object manager general director landlord
    tenant lessor lessee seller buyer customer provider contractor morocco moroccan court law
    labor labour salary social fund";

const ARABIC: &str = "
    و في من على إلى عن أو مع بين هذا هذه ذلك قد كما حيث
    الزبون زبون العميل البائع البائعة المشتري المشترية المكري المكرية المكتري المكترية المؤجر المستأجر
    المشغل المشغلة الأجير الأجيرة االجير الوكيل الموكل الواهب الموهوب الموثق الكفيل المدين الدائن المقاول
    المقاولة المؤمن المستفيد المالك العارض العارضة المدعي المدعية المدعى عليه عليها الشريك الشركاء
    المسير الطرف الطرفان الطرفين الأول الأولى الثاني الثانية الثالث مقدم الخدمة صاحب المشروع
    السيد السيدة السادة المحترم المحترمة
    رئيس مدير عام المدير العام تنفيذي مطور مستقل مهندس محام محامي محامية عدل
    الراشد الرشيد الرشيدة
    مغربي مغربية المغربي المغربية الجنسية
    عقد العقد عقود البند المادة الفصل الفصول الباب تمهيد ملحق الملحق موضوع الموضوع التوقيع توقيع
    الشركة شركة المؤسسة المقر الاجتماعي ذات المسؤولية المحدودة ش.م.م
    المحكمة محكمة الابتدائية ابتدائية التجارية الإدارية الاستئناف النقض وزارة وزير الوزير
    المملكة ظهير الظهير قانون القانون الالتزامات والعقود مدونة الشغل الجريدة الرسمية بنك المغرب
    المحافظة العقارية الصندوق الوطني للضمان الضمان
    دعوى الدعوى دعاوى
    درهم درهما دراهم مبلغ المبلغ ثمن الثمن السومة الكرائية الوجيبة التأمين الضمانة";

/// Moroccan cities and the country. A city alone says little and the contract needs it ("Fait à
/// Casablanca"); as the end of an address it is hidden with it.
const CITIES: &str = "
    agadir, al hoceima, asilah, azilal, azrou, beni mellal, benslimane, berkane, berrechid,
    bouskoura, casablanca, chefchaouen, dakhla, el jadida, errachidia, essaouira, fès, fnideq,
    guelmim, guéliz, ifrane, inezgane, kénitra, khémisset, khénifra, khouribga, ksar el kébir,
    laâyoune, larache, marrakech, martil, meknès, mohammedia, nador, ouarzazate, ouezzane, oujda,
    rabat, safi, salé, sefrou, settat, skhirat, tanger, tangier, taroudant, taza, témara, tétouan,
    tiznit, zagora, maroc, morocco,
    أكادير, الحسيمة, أصيلة, بني ملال, بركان, برشيد, الدار البيضاء, الدارالبيضاء, شفشاون, الداخلة,
    الجديدة, الرشيدية, الصويرة, فاس, الفنيدق, كلميم, إفران, القنيطرة, الخميسات, خنيفرة, خريبكة,
    القصر الكبير, العيون, العرائش, مراكش, مرتيل, مكناس, المحمدية, الناظور, ورزازات, وزان, وجدة,
    الرباط, آسفي, سلا, صفرو, سطات, الصخيرات, طنجة, تارودانت, تازة, تمارة, تطوان, تيزنيت, زاكورة,
    المغرب";

fn cities() -> impl Iterator<Item = &'static str> {
    CITIES.split(',').map(str::trim)
}

/// "loi n° 67-12", "Article 269", "الفصل 269", "القانون رقم 67.12", "ظهير": what follows is a law.
static LAW_BEFORE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:\b(?:loi|dahir|décret|arrêté|articles?|arts?\.?|law|act)|قانون|ظهير|مرسوم|فصل|الفصول|المادة|المواد|البند)[\s:]*(?:n°|nº|no\.?|n\.|رقم|عدد)?[\s:]*$",
    )
    .unwrap()
});

/// The value itself starts with the word: "الفصل 269".
static LAW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:loi|dahir|article|art\.|الفصل|المادة|البند|القانون|ظهير)\s*(?:n°|رقم)?\s*[\d.\-/]*$|^\d[\d.,\-/ ]*(?:D\.?O\.?C|ق\.?\s?ل\.?\s?ع)").unwrap()
});

static MONEY_AFTER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:[.,]\d{1,2})?\s*(?:dhs?\b|mad\b|dirhams?|euros?|€|درهم)").unwrap()
});

static CITY_NAMES: LazyLock<HashSet<String>> = LazyLock::new(|| cities().map(plain).collect());

/// Lower case and without accents: contracts write "DUREE" for "Durée", and "الاول" for "الأول".
fn plain(word: &str) -> String {
    let letters = word.nfd().filter(|c| !is_combining_mark(*c));
    letters.flat_map(char::to_lowercase).collect()
}

pub fn is_city(words: &str) -> bool {
    CITY_NAMES.contains(&plain(words))
}

/// True when `word`, in any case, belongs to contracts in general rather than to a person.
pub fn is_common(word: &str) -> bool {
    WORDS.contains(&plain(word))
}

/// The same, without the small words that names can have too ("EL AMRI", "De La Tour").
pub fn is_contract_word(word: &str) -> bool {
    word.chars().count() >= 4 && is_common(word)
}

/// The number that ends at the end of `before` is an amount or the reference of a law.
pub fn is_law_or_money(before: &str, after: &str) -> bool {
    LAW_BEFORE.is_match(before) || MONEY_AFTER.is_match(after)
}

/// True when what the model found must stay visible.
pub fn must_stay(text: &str, found: &Found) -> bool {
    let value = &text[found.start..found.end];
    let mut words = value
        .split(|c: char| !(c.is_alphanumeric() || c == '-' || c == '.'))
        .map(|word| word.trim_matches(['-', '.']))
        .filter(|word| !word.is_empty())
        .peekable();
    if words.peek().is_none() {
        return true; // Only lines and dots.
    }
    let mut only_common =
        || words.all(|word| is_common(word) || word.chars().all(char::is_numeric));
    let digits = value.chars().filter(|c| c.is_numeric()).count();
    let is_law_or_money = || {
        let is_number = !value.contains(char::is_alphabetic);
        let (before, after) = (&text[..found.start], &text[found.end..]);
        LAW.is_match(value) || is_number && is_law_or_money(before, after)
    };
    match found.label.family() {
        Label::Person | Label::Org | Label::Username => only_common(),
        Label::Address => is_law_or_money() || digits == 0 && only_common(),
        Label::Phone => digits < 6 || is_law_or_money(),
        Label::IdNumber | Label::Financial => digits < 3 || is_law_or_money(),
        Label::Secret => is_law_or_money(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stays(before: &str, value: &str, after: &str, label: Label) -> bool {
        let text = format!("{before}{value}{after}");
        let start = before.len();
        must_stay(
            &text,
            &Found {
                start,
                end: start + value.len(),
                label,
            },
        )
    }

    #[test]
    fn contract_words_stay() {
        for word in [
            "LE MANDANT",
            "Société",
            "الزبون",
            "GARANTIES ANNEXES",
            "S.A.R.L",
            "مغربي",
            "Tanger",
            "Caisse Nationale de Sécurité Sociale, etc.",
            "Bank Al-Maghrib",
            "D'ASSURANCE",
        ] {
            assert!(stays("", word, "", Label::Person), "{word}");
        }
    }

    #[test]
    fn names_do_not_stay() {
        for name in [
            "Karim El Fassi",
            "كريم الفاسي",
            "Garantie Atlas",
            "SALÉ Karim",
            "Agence Immo Horizon",
        ] {
            assert!(!stays("", name, "", Label::Person), "{name}");
        }
    }

    #[test]
    fn laws_and_amounts_stay() {
        assert!(stays("la loi n° ", "67-12", " régissant", Label::Address));
        assert!(stays("في ", "الفصل 269", " من", Label::Address));
        assert!(stays(
            "طبقا للقانون رقم ",
            "67.12",
            " المتعلق",
            Label::IdNumber
        ));
        assert!(stays(
            "au capital de ",
            "123.456.789",
            " DH",
            Label::IdNumber
        ));
        assert!(!stays("ICE ", "001234567000089", "", Label::IdNumber));
        assert!(!stays(
            "au ",
            "12 rue des Orangers, Casablanca",
            ".",
            Label::Address
        ));
    }
}

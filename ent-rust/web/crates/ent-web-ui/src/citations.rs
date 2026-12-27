//! Recueil de citations antiques (DESIGN_SYSTEM_SCOLIA.md §10). Chaque entrée a été confrontée à une page
//! qui donne le texte et la référence (adresse dans `source`), le 26/12/2026. Traductions françaises de
//! ScolIA, faites d'après l'original ou la traduction anglaise de la source. Ne rien ajouter sans source
//! vérifiable : une phrase sans référence n'est pas attribuée.

/// Une citation : texte français, auteur, référence dans l'œuvre et page de vérification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Citation {
    pub texte: &'static str,
    pub auteur: &'static str,
    pub reference: &'static str,
    pub source: &'static str,
}

const fn c(
    texte: &'static str,
    auteur: &'static str,
    reference: &'static str,
    source: &'static str,
) -> Citation {
    Citation {
        texte,
        auteur,
        reference,
        source,
    }
}

pub const CITATIONS: [Citation; 17] = [
    c("En enseignant, les hommes apprennent.", "Sénèque", "Lettres à Lucilius, 7, 8",
      "https://sententiaeantiquae.com/2019/05/19/learning-from-students-in-the-classroom/"),
    c("À qui ne sait vers quel port il navigue, aucun vent n'est favorable.", "Sénèque", "Lettres à Lucilius, 71, 3",
      "https://quoteinvestigator.com/2011/11/25/favorable-wind/"),
    c("L'étonnement est le seul commencement de la philosophie.", "Platon", "Théétète, 155d",
      "https://atlas.perseus.tufts.edu/library/passage/urn:cts:greekLit:tlg0059.tlg006.perseus-eng2:155/xml/"),
    c("Tous les hommes désirent naturellement savoir.", "Aristote", "Métaphysique, A, 1",
      "https://faculty.uca.edu/rnovy/Aristotle-Metaphysics.htm"),
    c("Apprendre beaucoup de choses n'enseigne pas à comprendre.", "Héraclite", "fragment 40 (Diels-Kranz)",
      "https://en.wikisource.org/wiki/Fragments_of_Heraclitus"),
    c("Donnez-moi un point d'appui et je soulèverai la Terre.", "Archimède", "rapporté par Pappus, Collection, VIII",
      "https://math.nyu.edu/Archimedes/Lever/LeverIntro.html"),
    c("Je vieillis en apprenant toujours beaucoup de choses.", "Solon", "cité par Plutarque, Vie de Solon, 2",
      "https://penelope.uchicago.edu/Thayer/E/Roman/Texts/Plutarch/Lives/Solon*.html"),
    c("L'esprit n'est pas un vase à remplir, mais un bois qu'on allume.", "Plutarque", "Comment écouter, 48c",
      "http://jordanbell.info/quotes/plutarch.html"),
    c("Ces études nourrissent la jeunesse et charment la vieillesse.", "Cicéron", "Pour Archias, 16",
      "https://cts.perseids.org/read/latinLit/phi0474/phi016/perseus-eng2/9-16"),
    c("Si tu as un jardin près de ta bibliothèque, il ne te manquera rien.", "Cicéron", "Lettres à ses proches, 9, 4",
      "https://wist.info/cicero-marcus-tullius/43635/"),
    c("Qui a commencé a fait la moitié : ose savoir, commence.", "Horace", "Épîtres, 1, 2, 40",
      "https://wist.info/horace/32340/"),
    c("Il fuit, le temps irréparable.", "Virgile", "Géorgiques, III, 284",
      "https://en.wikipedia.org/wiki/Tempus_fugit"),
    c("Ce ne sont pas les choses qui troublent les hommes, mais les jugements qu'ils portent sur elles.", "Épictète",
      "Manuel, 5", "https://cts.perseids.org/read/greekLit/tlg0557/tlg002/perseus-eng4/5"),
    c("Ce qui n'est pas utile à l'essaim n'est pas utile à l'abeille.", "Marc Aurèle", "Pensées, VI, 54",
      "https://wist.info/marcus-aureleus/41389/"),
    c("Je suis homme : rien de ce qui est humain ne m'est étranger.", "Térence",
      "Le Bourreau de soi-même, v. 77", "https://en.wikiquote.org/wiki/Heauton_Timorumenos"),
    c("La goutte creuse la pierre.", "Ovide", "Pontiques, IV, 10, 5",
      "https://culture.wursten.be/a-water-drop-hollows-a-stone/"),
    c("La concorde fait grandir les petites choses ; la discorde ruine les plus grandes.", "Salluste",
      "Guerre de Jugurtha, 10", "https://wist.info/sallust/25455/"),
];

/// Citation d'un rang donné (le recueil tourne) : le même rang donne toujours la même.
pub fn citation(rang: usize) -> Citation {
    CITATIONS[rang % CITATIONS.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recueil_de_15_a_20_citations_toutes_sourcees_et_distinctes() {
        assert!((15..=20).contains(&CITATIONS.len()));
        for x in CITATIONS {
            assert!(
                !x.auteur.is_empty() && !x.reference.is_empty(),
                "{}",
                x.texte
            );
            assert!(x.source.starts_with("http"), "{}", x.texte);
        }
        let textes: std::collections::HashSet<_> = CITATIONS.iter().map(|x| x.texte).collect();
        assert_eq!(textes.len(), CITATIONS.len());
        assert_eq!(citation(CITATIONS.len()), citation(0));
    }
}

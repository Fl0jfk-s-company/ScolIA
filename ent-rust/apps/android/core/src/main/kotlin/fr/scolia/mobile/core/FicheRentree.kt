package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// « Fiche de rentrée » (socle 4, lot A8, famille) : confirmer en un geste (« rien n'a changé ») ou corriger chaque section de la fiche
// du titulaire, puis l'envoyer à l'établissement. Sources : `ent-types/src/fiche_rentree.rs` (`FicheRentreeDto`, `SectionFicheDto`,
// `EnfantFicheDto`, `ReponseSectionDto`) ; routes `GET /fiche-rentree/mes-fiches`, `PUT /fiche-rentree/mes-fiches/{id}/sections/{section}`,
// `POST /fiche-rentree/mes-fiches/{id}/envoyer`. Le serveur décide de tout (droits, états, bornes) et revérifie l'envoi. Données
// personnelles : jamais gardées hors ligne.

@Serializable
data class SectionFiche(
    val section: String,
    /** `a_faire`, `inchange` ou `modifie`. */
    val etat: String,
    val remarque: String? = null,
)

@Serializable
data class EnfantFiche(@SerialName("eleve_id") val eleveId: String, val prenom: String)

@Serializable
data class FicheRentree(
    val id: String,
    @SerialName("annee_scolaire") val anneeScolaire: String,
    val message: String? = null,
    @SerialName("cloture_prevue_le") val cloturePrevueLe: String? = null,
    /** `a_faire`, `en_cours`, `envoyee`, `traitee`, `dispensee`. */
    val etat: String,
    val enfants: List<EnfantFiche> = emptyList(),
    val sections: List<SectionFiche> = emptyList(),
)

@Serializable
data class ReponseSectionSaisie(val etat: String, val remarque: String? = null)

object FicheRentreeMobile {
    val MODULE = Module("FICHE_RENTREE", "Fiche de rentrée", 173, "formulaire")

    /** Les familles (titulaires) ; le serveur décide des fiches ouvertes pour la personne. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.FAMILLE }

    const val REMARQUE_MAX = 1000
    const val REPONSE_ENREGISTREE = "Réponse enregistrée."
    const val ENVOYEE = "Fiche envoyée à l'établissement. Merci."
    const val AUCUNE = "Aucune fiche de rentrée à remplir : l'établissement n'a pas ouvert de campagne pour vous."
    const val AIDE_CHANGE = "Le secrétariat met votre dossier à jour. N'écrivez ni mot de passe ni donnée de santé."

    fun libelleSection(code: String): String = when (code) {
        "coordonnees" -> "Vos coordonnées (téléphone, e-mail)"
        "adresse" -> "Votre adresse"
        "responsables" -> "Les responsables de l'enfant"
        "urgence" -> "Les personnes à prévenir en cas d'urgence"
        "remise" -> "Les personnes autorisées à venir chercher l'enfant"
        "preferences" -> "Vos préférences de contact"
        "consentements" -> "Vos autorisations et consentements"
        "assurance" -> "L'assurance scolaire"
        else -> "Autre information"
    }

    fun libelleEtat(etat: String): String = when (etat) {
        "a_faire" -> "À faire"
        "en_cours" -> "En cours"
        "envoyee" -> "Envoyée à l'établissement"
        "traitee" -> "Prise en compte par l'établissement"
        "dispensee" -> "Dispensée"
        else -> "État inconnu"
    }

    /** La famille peut encore répondre et envoyer. */
    fun modifiable(f: FicheRentree): Boolean = f.etat == "a_faire" || f.etat == "en_cours"

    fun sectionsRestantes(f: FicheRentree): Int = f.sections.count { it.etat == "a_faire" }

    /** L'envoi est proposé quand toutes les sections ont une réponse (le serveur revérifie). */
    fun peutEnvoyer(f: FicheRentree): Boolean = modifiable(f) && f.sections.isNotEmpty() && sectionsRestantes(f) == 0

    fun resumeRestant(f: FicheRentree): String = when (val n = sectionsRestantes(f)) {
        0 -> "Toutes les sections sont confirmées : vous pouvez envoyer la fiche."
        1 -> "Il reste 1 section à confirmer."
        else -> "Il reste $n sections à confirmer."
    }

    /** « Léa », « Léa et Tom », « Léa, Tom et Zoé » (ordre du serveur). */
    fun libelleEnfants(l: List<EnfantFiche>): String {
        val noms = l.map { it.prenom.trim() }.filter { it.isNotEmpty() }
        return when (noms.size) {
            0 -> "vos enfants"
            1 -> noms[0]
            else -> noms.dropLast(1).joinToString(", ") + " et " + noms.last()
        }
    }

    fun resumeSection(s: SectionFiche): String = when (s.etat) {
        "inchange" -> "Rien n'a changé"
        "modifie" -> "Ça a changé : ${s.remarque.orEmpty()}"
        else -> "Sans réponse"
    }

    /** Remarque nettoyée pour « ça a changé » : 1 à 1 000 caractères, sinon `null`. */
    fun remarque(texte: String): String? = texte.trim().takeIf { it.isNotEmpty() && it.length <= REMARQUE_MAX }

    val INCHANGE = ReponseSectionSaisie("inchange")

    fun modifie(texte: String): ReponseSectionSaisie? = remarque(texte)?.let { ReponseSectionSaisie("modifie", it) }

    /** Les fiches à remplir d'abord, puis par année décroissante ; ordre stable. */
    fun trier(l: List<FicheRentree>): List<FicheRentree> =
        l.sortedWith(compareBy<FicheRentree> { !modifiable(it) }.thenByDescending { it.anneeScolaire }.thenBy { it.id })

    fun intention(verbe: String, cle: String): String = "fiche-rentree-$verbe:$cle"

    fun familleRepondre(ficheId: String, section: String): String = intention("repondre", "$ficheId:$section:")

    /** La remarque fait partie de l'intention : la corriger après un échec réseau est une autre réponse (autre clé). */
    fun intentionRepondre(ficheId: String, section: String, r: ReponseSectionSaisie): String =
        familleRepondre(ficheId, section) + r.etat + "\u001F" + r.remarque.orEmpty()
}

suspend fun ApiClient.mesFichesRentree(): List<FicheRentree> =
    get("/fiche-rentree/mes-fiches", ListSerializer(FicheRentree.serializer()))

suspend fun ApiClient.repondreSectionFiche(ficheId: String, section: String, corps: ReponseSectionSaisie, cle: String? = null): FicheRentree =
    put(
        "/fiche-rentree/mes-fiches/${ApiClient.seg(ficheId)}/sections/${ApiClient.seg(section)}",
        json.encodeToString(ReponseSectionSaisie.serializer(), corps),
        FicheRentree.serializer(),
        cle = cle,
    )

suspend fun ApiClient.envoyerFicheRentree(ficheId: String, cle: String? = null): FicheRentree =
    post("/fiche-rentree/mes-fiches/${ApiClient.seg(ficheId)}/envoyer", "{}", FicheRentree.serializer(), cle = cle)

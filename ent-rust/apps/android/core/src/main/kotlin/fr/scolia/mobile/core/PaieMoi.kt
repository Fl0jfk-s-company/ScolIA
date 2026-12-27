package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.time.format.DateTimeParseException
import java.util.Locale

// « Mon espace RH » (socle 49, lot RH-S1) : mes échéances et mes visites, en lecture seule.
//
// Le serveur décide de tout (`ent-api/src/paie_moi.rs`) : le salarié est retrouvé par sa session, l'avis d'une visite ne
// sort jamais, les échéances de l'employeur (DPAE, DSN) ne sortent pas. Ce fichier copie les DTO
// (`ent-types/src/paie_moi.rs`), appelle les deux routes et porte les textes de l'écran. Les bulletins viendront du coffre
// de documents quand le lot RH16 les y déposera : rien ici n'en simule. Fichier à part (fonctions d'extension).

// ---------- Modèles (copie de `ent-types::paie_moi`) ----------

@Serializable
data class MonEcheance(
    val nature: String,
    val le: String,
    val niveau: String,
    @SerialName("jours_restants") val joursRestants: Int,
)

@Serializable
data class MaVisite(
    val motif: String,
    val etat: String,
    @SerialName("prevue_le") val prevueLe: String? = null,
    @SerialName("realisee_le") val realiseeLe: String? = null,
)

/** Une de mes formations obligatoires (`ent-types::paie_rh::SituationObligationDto`). */
@Serializable
data class MaFormationObligatoire(
    @SerialName("type_habilitation") val type: String,
    val echeance: String? = null,
    val statut: String,
)

/** Mon IBAN chez un employeur : des masques seulement (`ent-types::paie_virements::MonIbanDto`). */
@Serializable
data class MonIban(
    @SerialName("salarie_id") val salarieId: String,
    val employeur: String,
    @SerialName("iban_masque") val ibanMasque: String? = null,
    @SerialName("en_attente_masque") val enAttenteMasque: String? = null,
    @SerialName("dernier_refus") val dernierRefus: String? = null,
)

@Serializable
private data class DemanderMonIbanBody(val iban: String, @SerialName("mot_de_passe") val motDePasse: String)

// ---------- Appels ----------

object CheminsPaieMoi {
    const val ECHEANCES = "/rh/moi/echeances"
    const val VISITES = "/rh/moi/visites"
    const val IBAN = "/rh/moi/iban"
    const val OBLIGATIONS = "/rh/moi/obligations"
}

suspend fun ApiClient.paieMesObligations(): List<MaFormationObligatoire> =
    get(CheminsPaieMoi.OBLIGATIONS, ListSerializer(MaFormationObligatoire.serializer()))

suspend fun ApiClient.paieMesIbans(): List<MonIban> = get(CheminsPaieMoi.IBAN, ListSerializer(MonIban.serializer()))

/** Demande un changement d'IBAN, confirmé par le mot de passe ; une autre personne le valide. Aucune valeur gardée. */
suspend fun ApiClient.paieDemanderMonIban(salarieId: String, iban: String, motDePasse: String) {
    postSansReponse(
        "${CheminsPaieMoi.IBAN}/${ApiClient.seg(salarieId)}",
        json.encodeToString(DemanderMonIbanBody.serializer(), DemanderMonIbanBody(iban.trim(), motDePasse)),
    )
}

/** Mes échéances ouvertes. Jamais mises en cache hors ligne : elles sont datées. */
suspend fun ApiClient.paieMesEcheances(): List<MonEcheance> =
    get(CheminsPaieMoi.ECHEANCES, ListSerializer(MonEcheance.serializer()))

/** Mes visites (motif, état, dates), sans l'avis. */
suspend fun ApiClient.paieMesVisites(): List<MaVisite> =
    get(CheminsPaieMoi.VISITES, ListSerializer(MaVisite.serializer()))

// ---------- Logique d'écran (mêmes textes que le web) ----------

object PaieMoi {
    const val AUCUNE_ECHEANCE = "Rien à signaler : aucune échéance ouverte vous concernant."
    const val AUCUNE_VISITE = "Aucune visite enregistrée."
    const val IBAN_ENVOYE = "Demande envoyée : votre gestionnaire doit la valider."
    const val SANS_DOSSIER = "Votre dossier RH n'est pas encore ouvert. Voyez le secrétariat."
    const val AVIS_CONFIDENTIEL = "L'avis du service de santé au travail ne figure jamais ici."

    fun libelleNature(code: String): String = when (code) {
        "fin_essai" -> "Fin de période d'essai"
        "fin_cdd" -> "Fin de CDD"
        "visite" -> "Visite d'information et de prévention"
        "entretien_parcours" -> "Entretien de parcours professionnel"
        "bilan_8_ans" -> "Bilan à huit ans"
        "titre_sejour" -> "Titre de séjour"
        else -> "Échéance"
    }

    fun libelleNiveau(code: String): String = when (code) {
        "depassee" -> "Dépassée"
        "aujourdhui" -> "Aujourd'hui"
        "proche" -> "Proche"
        else -> "À venir"
    }

    fun libelleFormation(code: String): String = when (code) {
        "sst" -> "Sauveteur secouriste du travail"
        "incendie" -> "Sécurité incendie"
        "electrique" -> "Habilitation électrique"
        "hygiene_alimentaire" -> "Hygiène alimentaire"
        "produits_chimiques" -> "Produits chimiques"
        "travail_en_hauteur" -> "Travail en hauteur"
        "caces" -> "Conduite d'engins (CACES)"
        else -> "Formation obligatoire"
    }

    fun libelleSituation(code: String): String = when (code) {
        "manquante" -> "Manquante"
        "expiree" -> "Périmée"
        "a_renouveler" -> "À renouveler"
        else -> "À jour"
    }

    /** « Aucune attestation », « Périmée depuis le… », « À recycler avant le… », « Valable jusqu'au… ». */
    fun phraseFormation(f: MaFormationObligatoire): String {
        val le = f.echeance?.let { date(it) }
        return when {
            f.statut == "manquante" -> "Aucune attestation"
            le == null -> "Sans échéance"
            f.statut == "expiree" -> "Périmée depuis le $le"
            f.statut == "a_renouveler" -> "À recycler avant le $le"
            else -> "Valable jusqu'au $le"
        }
    }

    fun libelleMotif(code: String): String = when (code) {
        "embauche" -> "Visite d'embauche"
        "periodique" -> "Visite périodique"
        "reprise" -> "Visite de reprise"
        "pre_reprise" -> "Visite de pré-reprise"
        "suivi_renforce" -> "Suivi renforcé"
        else -> "Visite"
    }

    fun libelleEtat(code: String): String = when (code) {
        "a_demander" -> "À demander"
        "demandee" -> "Demandée"
        "realisee" -> "Réalisée"
        else -> "En cours"
    }

    /** « Dans 8 jours », « Demain », « Aujourd'hui », « En retard de 6 jours ». */
    fun phraseDelai(jours: Int): String = when {
        jours == 0 -> "Aujourd'hui"
        jours == 1 -> "Demain"
        jours > 1 -> "Dans $jours jours"
        jours == -1 -> "En retard d'un jour"
        else -> "En retard de ${-jours} jours"
    }

    private val FORMAT = DateTimeFormatter.ofPattern("d MMMM yyyy", Locale.FRENCH)

    /** « 15 décembre 2026 » ; une date illisible est rendue telle quelle. */
    fun date(iso: String): String = try {
        LocalDate.parse(iso).format(FORMAT)
    } catch (e: DateTimeParseException) {
        iso
    }

    /** Par date puis par nature (le serveur trie déjà ; garde-fou local). */
    fun trierEcheances(l: List<MonEcheance>): List<MonEcheance> = l.sortedWith(compareBy({ it.le }, { it.nature }))

    /** « Prévue le 20 décembre 2026 », « Réalisée le 3 novembre 2026 », sinon vide. */
    fun detailVisite(v: MaVisite): String = when {
        v.realiseeLe != null -> "Réalisée le ${date(v.realiseeLe)}"
        v.prevueLe != null -> "Prévue le ${date(v.prevueLe)}"
        else -> ""
    }
}

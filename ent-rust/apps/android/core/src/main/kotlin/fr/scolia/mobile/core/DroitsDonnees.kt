package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Mes droits sur mes données, côté famille et élève (socle 27, lot G3a ; RGPD) ----------
// Sources : `ent-api/src/rgpd_droits.rs` (`GET`/`POST /rgpd/mes-demandes`), `ent-types/src/rgpd_droits.rs` (`DepotBody`,
// `SuiviDemandeDto`), `ent-db/src/droits_demandes.rs` (`QUALITES`, `DROITS`). Une personne connectée dépose une demande d'accès,
// de rectification, d'effacement… pour elle-même ou pour l'enfant dont elle est titulaire de l'autorité parentale, et suit son avancement.
// Le serveur juge la qualité et le lien (refus neutre, jamais la cause) ; les qualités qui exigent une pièce (tiers, mandataire,
// parent sans autorité) passent par le guichet. Aucune donnée personnelle n'est affichée ici, seulement l'état de la demande.
// Jamais en cache hors ligne : la demande doit être celle de l'instant.

@Serializable
data class SuiviDemandeDroits(
    val id: String,
    val reference: String,
    @SerialName("recue_le") val recueLe: String,
    @SerialName("echeance_effective") val echeanceEffective: String,
    val etat: String,
    /** Phrase prête à afficher, écrite par le serveur. */
    val avancement: String = "",
    val droits: List<String> = emptyList(),
    @SerialName("prolongee_jusqu_au") val prolongeeJusquAu: String? = null,
    @SerialName("prolongation_motif") val prolongationMotif: String? = null,
    @SerialName("reponse_resume") val reponseResume: String? = null,
)

@Serializable
data class DepotDroitsCorps(
    val qualite: String,
    @SerialName("sujet_type") val sujetType: String,
    @SerialName("sujet_id") val sujetId: String? = null,
    val droits: List<String>,
    @SerialName("perimetre_texte") val perimetreTexte: String? = null,
)

/** Réponse au dépôt : l'appli n'en garde que la référence. */
@Serializable
data class DemandeDeposee(val id: String = "", val reference: String = "")

/** Pour qui la demande est déposée. */
data class PourQui(val qualite: String, val sujetType: String, val sujetId: String?, val libelle: String)

object DroitsDonnees {
    val MODULE = Module("DROITS_DONNEES", "Mes droits sur mes données", 163, "valide")

    /** Famille et élève ; le personnel passe par le guichet de l'établissement. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.FAMILLE || c.profil == Profil.ELEVE }

    const val PERIMETRE_MAX = 2000
    const val AUCUNE = "Aucune demande déposée."
    const val DEPOSEE = "Votre demande est enregistrée."
    const val CHOISIR_DROIT = "Cochez au moins un droit."
    const val REFUS = "Cette demande ne peut pas être déposée ici. Adressez-vous à l'établissement ou à son délégué à la protection des données."
    const val MENTION = "Le délai de réponse est d'un mois, prolongeable de deux si la demande est complexe. L'identité du demandeur peut être vérifiée."

    /** Droits exercables, dans l'ordre d'affichage (codes du serveur). */
    val DROITS = listOf(
        "acces" to "Accès à mes données",
        "rectification" to "Rectification",
        "effacement" to "Effacement",
        "limitation" to "Limitation du traitement",
        "opposition" to "Opposition",
        "portabilite" to "Portabilité",
        "consultations" to "Qui a consulté mon dossier",
    )

    fun libelleDroit(code: String) = DROITS.firstOrNull { it.first == code }?.second ?: code

    fun libelleEtat(e: String) = when (e) {
        "recue" -> "Reçue"
        "identite_a_verifier" -> "Identité à vérifier"
        "en_cours" -> "En cours"
        "a_relire" -> "À relire"
        "prete" -> "Prête"
        "remise" -> "Remise"
        "close" -> "Close"
        "refusee" -> "Refusée"
        else -> e
    }

    /** « 25/12/2026 » à partir d'une date ISO ; un format inattendu est rendu tel quel. */
    fun dateFr(iso: String): String {
        val j = iso.take(10).split("-")
        return if (j.size == 3 && j[0].length == 4) "${j[2]}/${j[1]}/${j[0]}" else iso
    }

    fun titre(s: SuiviDemandeDroits) = "${s.reference} · ${libelleEtat(s.etat)}"

    fun detail(s: SuiviDemandeDroits): String = listOfNotNull(
        s.droits.joinToString(", ") { libelleDroit(it) }.ifBlank { null },
        "reçue le ${dateFr(s.recueLe)}",
        "réponse due avant le ${dateFr(s.prolongeeJusquAu ?: s.echeanceEffective)}",
    ).joinToString(" · ")

    /** Les demandes en cours d'abord (ni remises, ni closes, ni refusées), puis les plus récentes. */
    fun trier(l: List<SuiviDemandeDroits>): List<SuiviDemandeDroits> {
        fun terminee(s: SuiviDemandeDroits) = s.etat in setOf("remise", "close", "refusee")
        return l.sortedWith(compareBy<SuiviDemandeDroits> { terminee(it) }.thenByDescending { it.recueLe }.thenBy { it.reference })
    }

    /** Choix proposés : l'élève pour lui-même (majeur ou mineur), la famille pour elle-même et pour chaque enfant dont elle est titulaire. */
    fun pourQuiEleve(eleveId: String?): List<PourQui> = listOf(
        PourQui("soi_meme", "eleve", eleveId, "Pour moi (je suis majeur·e)"),
        PourQui("eleve_mineur", "eleve", eleveId, "Pour moi (je suis mineur·e)"),
    )

    fun pourQuiFamille(enfants: List<Pair<String, String>>): List<PourQui> =
        listOf(PourQui("soi_meme", "personne", null, "Pour moi-même")) +
            enfants.map { (id, prenom) -> PourQui("titulaire_autorite", "eleve", id, "Pour mon enfant $prenom") }

    fun erreur(droits: Set<String>): String? = if (droits.isEmpty()) CHOISIR_DROIT else null

    fun corps(p: PourQui, droits: Set<String>, perimetre: String): DepotDroitsCorps =
        DepotDroitsCorps(
            p.qualite, p.sujetType, p.sujetId,
            DROITS.map { it.first }.filter { it in droits },  // ordre stable, sans doublon
            perimetre.replace("\r\n", "\n").trim().take(PERIMETRE_MAX).ifBlank { null },
        )

    /** Même demande (qui, quoi, précision) : même clé, donc un renvoi ne dépose pas deux demandes. */
    fun intention(c: DepotDroitsCorps) = "droits-donnees:${c.qualite}:${c.sujetId ?: "-"}:${c.droits.joinToString(",")}\u001F${c.perimetreTexte.orEmpty()}"
    const val FAMILLE_INTENTION = "droits-donnees:"

    fun libelleDeposee(r: DemandeDeposee) = if (r.reference.isBlank()) DEPOSEE else "$DEPOSEE Référence : ${r.reference}."
}

suspend fun ApiClient.mesDemandesDroits(): List<SuiviDemandeDroits> =
    get("/rgpd/mes-demandes", ListSerializer(SuiviDemandeDroits.serializer()))

suspend fun ApiClient.deposerDemandeDroits(corps: DepotDroitsCorps, cle: String? = null): DemandeDeposee =
    post("/rgpd/mes-demandes", json.encodeToString(DepotDroitsCorps.serializer(), corps), DemandeDeposee.serializer(), cle = cle)

package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull

// ---------- Informations de mon enfant : proposer une correction du dossier (socle 2, lot E5 ; ELV-18) ----------
// Sources : `ent-api/src/eleve_propositions.rs` (`GET /eleves/{id}/propositions/champs`, `GET`/`POST /eleves/{id}/propositions`,
// `POST /eleves/propositions/{id}/retrait`), `ent-types/src/propositions.rs`. Une famille (ou l'élève majeur) **propose** une valeur :
// jamais une modification directe, le secrétariat décide. Le serveur juge le lien, la majorité, les champs ouverts ; l'appli ne propose
// que les champs sans pièce justificative (le dépôt de pièce reste sur le web, comme sur l'écran web). Jamais en cache hors ligne.

@Serializable
data class ChampSignalable(
    val code: String,
    val libelle: String,
    @SerialName("piece_requise") val pieceRequise: Boolean = false,
    val sensible: Boolean = false,
)

@Serializable
data class ChampProposition(val champ: String, val propose: JsonElement = JsonNull, val decision: String? = null)

@Serializable
data class PropositionDossier(
    val id: String,
    val statut: String,
    val commentaire: String? = null,
    @SerialName("decision_code") val decisionCode: String? = null,
    @SerialName("decision_motif") val decisionMotif: String? = null,
    @SerialName("cree_le") val creeLe: String = "",
    val champs: List<ChampProposition> = emptyList(),
)

@Serializable
data class ResultatDepotProposition(
    @SerialName("en_attente") val enAttente: PropositionDossier? = null,
    @SerialName("appliquee_auto") val appliqueeAuto: PropositionDossier? = null,
)

@Serializable
data class DepotPropositionCorps(val champs: Map<String, JsonElement>, val commentaire: String? = null)

object PropositionsDossier {
    val MODULE = Module("PROPOSITIONS_DOSSIER", "Corriger le dossier de mon enfant", 159, "modifier")

    /** Famille et élève ; le serveur refuse l'élève mineur et juge le lien. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.FAMILLE || c.profil == Profil.ELEVE }

    const val VALEUR_MAX = 200
    const val COMMENTAIRE_MAX = 500
    const val AUCUN_CHAMP = "Aucune information ne peut être corrigée depuis l'appli pour le moment. Le secrétariat peut vous renseigner."
    const val AUCUNE_DEMANDE = "Aucune demande de correction."
    const val MENTION = "Vous proposez une correction : le secrétariat la vérifie avant de modifier le dossier. Les corrections d'état civil exigent une pièce justificative, à déposer sur le web."
    const val REFUS = "Cette correction ne peut pas être proposée ici."
    const val RETRAIT = "Demande retirée."

    /** Seuls les champs sans pièce se proposent ici : jamais une action qui échouerait. */
    fun demandables(l: List<ChampSignalable>) = l.filter { !it.pieceRequise }.sortedBy { it.libelle.lowercase() }

    /** Forme de saisie d'un champ (comme l'écran web). */
    enum class Forme { TEXTE, DATE, EMAIL, TEL, SEXE, PRENOMS }

    fun forme(code: String) = when (code) {
        "date_naissance" -> Forme.DATE
        "email_eleve" -> Forme.EMAIL
        "mobile_eleve" -> Forme.TEL
        "sexe" -> Forme.SEXE
        "prenoms" -> Forme.PRENOMS
        else -> Forme.TEXTE
    }

    fun aide(code: String): String? = when (forme(code)) {
        Forme.PRENOMS -> "Tous les prénoms, séparés par des virgules, le prénom usuel en premier."
        Forme.DATE -> "Au format AAAA-MM-JJ, par exemple 2012-09-30."
        Forme.SEXE -> "M ou F, comme à l'état civil."
        else -> null
    }

    private val DATE = Regex("""\d{4}-\d{2}-\d{2}""")

    private fun dateValide(s: String): Boolean {
        if (!DATE.matches(s)) return false
        val (a, m, j) = s.split("-").map { it.toInt() }
        val bissextile = (a % 4 == 0 && a % 100 != 0) || a % 400 == 0
        val max = when (m) { 2 -> if (bissextile) 29 else 28; 4, 6, 9, 11 -> 30; in 1..12 -> 31; else -> return false }
        return j in 1..max
    }

    /** Valeur JSON à envoyer pour un champ, ou le message à afficher (miroir de l'écran web). */
    fun valeur(code: String, saisie: String): Pair<JsonElement?, String?> {
        val s = saisie.trim()
        if (s.isEmpty()) return null to "Indiquez la nouvelle valeur."
        if (s.codePointCount(0, s.length) > VALEUR_MAX) return null to "La valeur ne peut pas dépasser $VALEUR_MAX caractères."
        return when (forme(code)) {
            Forme.DATE -> if (dateValide(s)) JsonPrimitive(s) to null else null to "Indiquez une date valide (AAAA-MM-JJ)."
            Forme.SEXE -> if (s == "M" || s == "F") JsonPrimitive(s) to null else null to "Choisissez « Masculin » ou « Féminin »."
            Forme.PRENOMS -> {
                val l = s.split(',').map { it.trim() }.filter { it.isNotEmpty() }
                if (l.isEmpty()) null to "Indiquez au moins un prénom." else JsonArray(l.map { JsonPrimitive(it) }) to null
            }
            else -> JsonPrimitive(s) to null
        }
    }

    fun commentaire(s: String): String? = s.replace("\r\n", "\n").trim().take(COMMENTAIRE_MAX).ifBlank { null }

    fun corps(code: String, valeur: JsonElement, commentaire: String) = DepotPropositionCorps(mapOf(code to valeur), commentaire(commentaire))

    fun libelleStatut(s: String) = when (s) {
        "en_attente" -> "En attente de décision"
        "acceptee" -> "Acceptée"
        "acceptee_partiellement" -> "Acceptée en partie"
        "refusee" -> "Refusée"
        "appliquee_auto" -> "Prise en compte"
        "expiree" -> "Expirée"
        "obsolete" -> "Retirée ou remplacée"
        else -> "Statut inconnu"
    }

    fun libelleMotif(code: String?) = when (code) {
        "a_corriger_dans_la_source" -> "Cette information est gérée par une source officielle : elle doit y être corrigée."
        "piece_insuffisante" -> "La pièce justificative est insuffisante."
        "valeur_incorrecte" -> "La valeur proposée n'a pas pu être retenue."
        "deja_traite" -> "Cette demande a déjà été traitée."
        "hors_perimetre" -> "Cette demande ne relève pas de la fiche de l'élève."
        "autre" -> "Voir la précision du secrétariat."
        "retiree" -> "Vous avez retiré cette demande."
        "remplacee" -> "Remplacée par une demande plus récente."
        "expiree" -> "Expirée sans décision."
        else -> null
    }

    /** Valeur proposée, lisible : texte tel quel, prénoms joints par une virgule. */
    fun valeurTexte(v: JsonElement): String = when (v) {
        is JsonNull -> "—"
        is JsonArray -> v.joinToString(", ") { valeurTexte(it) }
        is JsonObject -> "…"
        is JsonPrimitive -> v.contentOrNull ?: "—"
    }

    fun titre(p: PropositionDossier, libelles: Map<String, String>): String =
        p.champs.joinToString(", ") { libelles[it.champ] ?: it.champ }.ifBlank { "Demande" }

    fun detail(p: PropositionDossier): String = listOfNotNull(
        libelleStatut(p.statut),
        p.champs.firstOrNull()?.let { "valeur proposée : ${valeurTexte(it.propose)}" },
    ).joinToString(" · ")

    fun precision(p: PropositionDossier): String? = listOfNotNull(libelleMotif(p.decisionCode), p.decisionMotif?.takeIf { it.isNotBlank() }).joinToString(" ").ifBlank { null }

    fun retirable(p: PropositionDossier) = p.statut == "en_attente"

    /** Les demandes en attente d'abord, puis les plus récentes. */
    fun trier(l: List<PropositionDossier>) = l.sortedWith(compareBy<PropositionDossier> { it.statut != "en_attente" }.thenByDescending { it.creeLe }.thenBy { it.id })

    fun messageDepot(r: ResultatDepotProposition) = when {
        r.appliqueeAuto != null -> "Votre demande a été prise en compte."
        r.enAttente != null -> "Votre demande est transmise au secrétariat. Vous verrez sa décision ici."
        else -> "Votre demande n'a rien changé : la fiche contient déjà cette valeur."
    }

    fun famille(eleveId: String) = "propose-dossier:$eleveId:"
    fun intention(eleveId: String, c: DepotPropositionCorps) =
        famille(eleveId) + c.champs.entries.joinToString("|") { "${it.key}=${it.value}" } + "\u001F" + c.commentaire.orEmpty()
    fun intentionRetrait(id: String) = "retrait-proposition:$id"
}

suspend fun ApiClient.champsSignalables(eleveId: String): List<ChampSignalable> =
    get("/eleves/${ApiClient.seg(eleveId)}/propositions/champs", ListSerializer(ChampSignalable.serializer()))

suspend fun ApiClient.mesPropositionsDossier(eleveId: String): List<PropositionDossier> =
    get("/eleves/${ApiClient.seg(eleveId)}/propositions", ListSerializer(PropositionDossier.serializer()))

suspend fun ApiClient.proposerCorrection(eleveId: String, corps: DepotPropositionCorps, cle: String? = null): ResultatDepotProposition =
    post("/eleves/${ApiClient.seg(eleveId)}/propositions", json.encodeToString(DepotPropositionCorps.serializer(), corps), ResultatDepotProposition.serializer(), cle = cle)

suspend fun ApiClient.retirerProposition(id: String, cle: String? = null) {
    postSansReponse("/eleves/propositions/${ApiClient.seg(id)}/retrait", null, cle)
}

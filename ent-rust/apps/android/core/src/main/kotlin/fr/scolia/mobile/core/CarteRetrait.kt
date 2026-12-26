package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Accueil : vérifier une carte de retrait (socle 4, lot A5) ----------
// Sources : `ent-types/src/remise_gestes.rs` (`CarteVerifieeDto`), `ent-api/src/remise_gestes.rs` (`POST` pour que le code ne
// paraisse jamais dans une adresse), `ent-db` (droit `accueil.remise`, consultation tracée). Le code et la réponse restent en
// mémoire : jamais gardés sur le téléphone, jamais journalisés.

@Serializable
data class CodeCarteBody(val code: String) {
    override fun toString() = "CodeCarteBody(***)"
}

@Serializable
data class CarteVerifiee(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("eleve_nom") val eleveNom: String,
    @SerialName("eleve_prenom") val elevePrenom: String,
    val classe: String? = null,
    @SerialName("personne_id") val personneId: String,
    @SerialName("personne_nom") val personneNom: String,
    @SerialName("personne_prenom") val personnePrenom: String,
    val relation: String? = null,
    /** `autorisee`, `interdite`, `sans_cible`, `non_autorisee` (jugé aujourd'hui). */
    val verdict: String,
    @SerialName("absent_ce_matin") val absentCeMatin: Boolean = false,
    @SerialName("en_sortie") val enSortie: Boolean = false,
    val prevenu: Boolean = false,
    @SerialName("acces_interdit") val accesInterdit: Boolean = false,
)

object CarteRetrait {
    private const val ALPHABET = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789"
    private const val LONGUEUR = 20

    /** Même normalisation que le serveur (espaces et tirets ignorés, majuscules) ; `null` si ce n'est pas un code de carte. */
    fun normaliser(saisie: String): String? {
        val c = saisie.filter { !it.isWhitespace() && it != '-' }.uppercase()
        return c.takeIf { it.length == LONGUEUR && it.all { x -> x in ALPHABET } }
    }

    /** Même règle que le web : une exclusion en cours fait passer par la vie scolaire, jamais de feu vert. */
    fun autorisee(c: CarteVerifiee) = c.verdict == "autorisee" && !c.accesInterdit

    fun libelleVerdict(v: String) = when (v) {
        "autorisee" -> "Personne autorisée aujourd'hui"
        "interdite" -> "Ne pas remettre l'élève : prévenir la direction"
        "sans_cible" -> "Ne pas remettre : une interdiction est en vigueur, prévenir la direction"
        else -> "Cette personne n'est plus autorisée à prendre l'élève"
    }

    fun alertes(c: CarteVerifiee): List<String> = listOfNotNull(
        "Accès à l'établissement suspendu aujourd'hui.".takeIf { c.accesInterdit },
        "Noté absent ce matin.".takeIf { c.absentCeMatin },
        "Déjà en sortie.".takeIf { c.enSortie },
        "La famille a prévenu pour aujourd'hui.".takeIf { c.prevenu },
    ).ifEmpty { listOf("Aucun événement particulier aujourd'hui.") }

    const val MESSAGE_FORMAT = "Ce code n'est pas celui d'une carte de retrait (20 caractères)."
    const val MESSAGE_PIECE = "Vérifiez aussi la pièce d'identité de la personne avant toute remise."
}

suspend fun ApiClient.verifierCarteRetrait(code: String): CarteVerifiee =
    post("/accueil/cartes-retrait/verifier", json.encodeToString(CodeCarteBody.serializer(), CodeCarteBody(code)), CarteVerifiee.serializer())

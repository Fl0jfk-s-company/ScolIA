package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.ZoneId

// ---------- Coffre de documents de la famille (socle 7, lots D4 et D12 ; MQ-199, MB8c) ----------
// Sources : `ent-types/src/documents_coffre.rs` (`LigneCoffreDto`), `ent-api/src/documents_coffre.rs`
// (`GET /documents/coffre`, `GET /documents/coffre/{mise_a_disposition_id}/fichier`). Le serveur relit à chaque appel le lien
// avec l'enfant, la sensibilité et l'état du document : un document qui n'est pas le sien ou retiré répond « introuvable ».
// **Ouvrir un document pose l'accusé de première ouverture** (côté serveur) : l'ouverture ne se fait donc que sur un geste
// explicite, jamais par préchargement. Le PDF reste en mémoire (aucune copie durable, aucun partage) ; jamais en cache hors ligne.

/** Une ligne du coffre. `premiereOuvertureLe` vide tant que le document n'a jamais été ouvert. */
@Serializable
data class LigneCoffre(
    @SerialName("mise_a_disposition_id") val miseADispositionId: String,
    @SerialName("document_id") val documentId: String,
    @SerialName("nature_code") val natureCode: String = "",
    val titre: String,
    @SerialName("numero_affiche") val numeroAffiche: String? = null,
    @SerialName("eleve_id") val eleveId: String? = null,
    val sensibilite: String = "",
    val depuis: String,
    @SerialName("premiere_ouverture_le") val premiereOuvertureLe: String? = null,
    @SerialName("numero_version") val numeroVersion: Int = 1,
)

object CoffreDocuments {
    /** Aucune lecture ni ouverture ne doit passer par le cache hors ligne. */
    const val PREFIXE_CHEMINS = "/documents/"

    /** Un PDF commence par `%PDF-` ; tout autre contenu n'est pas affiché (le serveur envoie `nosniff`, l'appli aussi vérifie). */
    fun estPdf(octets: ByteArray): Boolean =
        octets.size > 5 && octets[0] == '%'.code.toByte() && octets[1] == 'P'.code.toByte() && octets[2] == 'D'.code.toByte() &&
            octets[3] == 'F'.code.toByte() && octets[4] == '-'.code.toByte()

    fun nonOuvert(l: LigneCoffre) = l.premiereOuvertureLe == null

    fun aOuvrir(l: List<LigneCoffre>): Int = l.count(::nonOuvert)

    /** Nouveaux d'abord, puis du plus récent au plus ancien. */
    fun ordonner(l: List<LigneCoffre>): List<LigneCoffre> =
        l.sortedWith(compareByDescending<LigneCoffre> { nonOuvert(it) }.thenByDescending { it.depuis })

    fun titre(l: LigneCoffre): String =
        l.titre.ifBlank { "Document" } + (l.numeroAffiche?.takeIf { it.isNotBlank() }?.let { " (n° $it)" } ?: "")

    fun detail(l: LigneCoffre, zone: ZoneId = ZoneId.systemDefault()): String {
        val recu = "Reçu le " + Individu.dateHeure(l.depuis, zone).substringBefore(" à")
        return if (nonOuvert(l)) "Nouveau · $recu" else recu
    }

    /** Prénom de l'enfant concerné, s'il est connu ; un document qui ne parle d'aucun élève n'a pas d'étiquette. */
    fun enfant(l: LigneCoffre, enfants: List<EnfantFamille>): String? = l.eleveId?.let { id -> enfants.firstOrNull { it.id == id }?.prenom }

    const val MENTION_OUVERTURE = "L'ouverture d'un document est enregistrée : l'établissement sait qu'il a été consulté."
    const val MESSAGE_ILLISIBLE = "Ce document ne peut pas être affiché sur le téléphone. Ouvrez-le depuis le site de l'établissement."
}

suspend fun ApiClient.coffre(): List<LigneCoffre> =
    get("/documents/coffre", ListSerializer(LigneCoffre.serializer()))

/** Octets du PDF d'une mise à disposition. À n'appeler que sur un geste explicite (accusé de première ouverture). */
suspend fun ApiClient.ouvrirDocument(miseADispositionId: String): ByteArray =
    getOctets("/documents/coffre/${ApiClient.seg(miseADispositionId)}/fichier")

// ---------- Module (registre) ----------

/** Coffre de documents (socle 7) : bulletins, attestations, documents reçus de l'établissement, en lecture. Famille seulement. */
val MODULE_DOCUMENTS = Module("DOCUMENTS", "Documents", 210, "liste")

val DECLARATION_DOCUMENTS = declarer(MODULE_DOCUMENTS) { it.profil == Profil.FAMILLE }

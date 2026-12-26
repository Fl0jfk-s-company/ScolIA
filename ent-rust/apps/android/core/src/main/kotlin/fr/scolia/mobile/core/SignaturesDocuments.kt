package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

// ---------- Signature de documents et parapheur (socle 7, lots D6 et D13) ----------
// Sources : `ent-types/src/documents_signature.rs`, `ent-api/src/documents_signatures.rs`. Le serveur relit à chaque appel
// qui peut lire et signer ; l'appli ne décide rien. Le PDF à signer reste en mémoire.

@Serializable
data class LigneASigner(
    @SerialName("signataire_id") val signataireId: String,
    @SerialName("circuit_id") val circuitId: String,
    @SerialName("document_id") val documentId: String,
    @SerialName("nature_code") val natureCode: String = "",
    val titre: String,
    val role: String = "",
    val echeance: String? = null,
    val modes: List<String> = emptyList(),
    @SerialName("formule_delegation") val formuleDelegation: String? = null,
)

@Serializable
data class DefiPasskeyDocument(
    @SerialName("defi_id") val defiId: String,
    val intention: String = "",
    val options: JsonObject,
)

@Serializable
data class DefiCodeDocument(
    @SerialName("defi_id") val defiId: String,
    @SerialName("canal_masque") val canalMasque: String,
)

@Serializable
data class SignatureFaite(
    @SerialName("circuit_complet") val circuitComplet: Boolean = false,
    val avertissement: String? = null,
)

object SignaturesDocuments {
    fun parPasskey(l: LigneASigner) = "passkey" in l.modes
    fun parCode(l: LigneASigner) = "code_sms" in l.modes

    /** Aucun mode en ligne : la signature se fait à l'établissement. */
    fun aLEtablissement(l: LigneASigner) = !parPasskey(l) && !parCode(l)

    fun echeance(l: LigneASigner): String? = l.echeance?.let { e ->
        val p = e.split("-")
        if (p.size == 3) "À signer avant le ${p[2]}/${p[1]}/${p[0]}" else null
    }

    fun message(f: SignatureFaite): String = f.avertissement ?: "Document signé."

    const val MENTION_PAPIER = "Cette signature se fait au secrétariat ou sur papier."
    const val MOTIF_TROP_COURT = "Dites pourquoi vous refusez (3 caractères au moins)."

    fun motifValide(m: String) = m.trim().length >= 3
}

suspend fun ApiClient.documentsASigner(): List<LigneASigner> =
    get("/signatures/a-signer", ListSerializer(LigneASigner.serializer()))

suspend fun ApiClient.parapheur(): List<LigneASigner> =
    get("/signatures/parapheur", ListSerializer(LigneASigner.serializer()))

suspend fun ApiClient.lireDocumentASigner(signataireId: String): ByteArray =
    getOctets("/signatures/signataires/${ApiClient.seg(signataireId)}/document")

suspend fun ApiClient.defiSignature(signataireId: String): DefiPasskeyDocument =
    postSansCorps("/signatures/signataires/${ApiClient.seg(signataireId)}/defi", DefiPasskeyDocument.serializer())

suspend fun ApiClient.signerParPasskey(defiId: String, credential: JsonObject): SignatureFaite =
    post(
        "/signatures/passkey",
        buildJsonObject { put("defi_id", defiId); put("credential", credential) }.toString(),
        SignatureFaite.serializer(),
    )

suspend fun ApiClient.demanderCodeSignature(signataireId: String): DefiCodeDocument =
    postSansCorps("/signatures/signataires/${ApiClient.seg(signataireId)}/code", DefiCodeDocument.serializer())

suspend fun ApiClient.signerParCode(signataireId: String, defiId: String, code: String): SignatureFaite =
    post(
        "/signatures/signataires/${ApiClient.seg(signataireId)}/code/verification",
        buildJsonObject { put("defi_id", defiId); put("code", code.trim()) }.toString(),
        SignatureFaite.serializer(),
    )

suspend fun ApiClient.refuserSignature(signataireId: String, motif: String) =
    envoyerSansReponse(
        "POST",
        "/signatures/signataires/${ApiClient.seg(signataireId)}/refus",
        buildJsonObject { put("motif", motif.trim()) }.toString(),
    )

// ---------- Module (registre) : le parapheur de la direction ----------

val MODULE_PARAPHEUR = Module("PARAPHEUR", "Parapheur", 206, "liste")

val DECLARATION_PARAPHEUR = declarer(MODULE_PARAPHEUR) { it.profil == Profil.PERSONNEL && it.aEtablissement("documents.signatures.gerer") }

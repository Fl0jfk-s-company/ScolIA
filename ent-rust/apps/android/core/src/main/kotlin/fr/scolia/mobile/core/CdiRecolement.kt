package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- CDI : récolement au scanner (socle 45, BIB9) ----------
// Sources : `ent-types/src/cdi_stock.rs` et `ent-db/src/cdi_stock.rs`. Droit `cdi.exemplaires`. Le mobile scanne et lit le
// bilan ; ouvrir et clore une campagne (déclarer des pertes) restent sur le web. Rien n'est gardé hors ligne (`/cdi/`).

@Serializable
data class RecolementCdi(
    val id: String,
    val libelle: String,
    @SerialName("ouvert_le") val ouvertLe: String = "",
    @SerialName("clos_le") val closLe: String? = null,
    val scannes: Long = 0,
)

@Serializable
data class LigneRecolementCdi(
    @SerialName("exemplaire_id") val exemplaireId: String,
    @SerialName("code_barres") val codeBarres: String,
    val titre: String = "",
)

@Serializable
data class BilanRecolementCdi(
    val attendus: Long = 0,
    val scannes: Long = 0,
    @SerialName("manquants_total") val manquantsTotal: Long = 0,
    val manquants: List<LigneRecolementCdi> = emptyList(),
    @SerialName("en_pret_mais_presents") val enPretMaisPresents: List<LigneRecolementCdi> = emptyList(),
    @SerialName("mal_ranges") val malRanges: List<LigneRecolementCdi> = emptyList(),
    val inconnus: List<String> = emptyList(),
)

@Serializable
data class ScanRecolementBody(@SerialName("code_barres") val codeBarres: String)

/** Logique d'écran pure (testée hors Android). */
object RecolementCdiRegles {
    val MODULE = Module("CDI_RECOLEMENT", "Inventaire du CDI", 261, "liste")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.a("cdi.exemplaires") }

    fun ouvertes(l: List<RecolementCdi>): List<RecolementCdi> = l.filter { it.closLe == null }

    /** Code-barres d'exemplaire accepté par le serveur (40 caractères au plus), sinon `null`. */
    fun code(lu: String): String? {
        val t = lu.trim()
        return t.takeIf { it.isNotEmpty() && it.length <= 40 && it.none { c -> c.isWhitespace() || c.isISOControl() } }
    }

    fun resume(b: BilanRecolementCdi): String = "${b.scannes} scannés · ${b.attendus} attendus · ${b.manquantsTotal} manquants"

    fun libelleLigne(l: LigneRecolementCdi): String = l.titre.ifBlank { "Document" }

    fun intentionScan(campagneId: String, code: String): String = "cdi-recolement:$campagneId:$code"
}

// ---------- Appels ----------

suspend fun ApiClient.recolementsCdi(): List<RecolementCdi> = get("/cdi/recolements", ListSerializer(RecolementCdi.serializer()))

suspend fun ApiClient.scannerRecolementCdi(campagneId: String, code: String, cle: String? = null): RecolementCdi =
    post(
        "/cdi/recolements/${ApiClient.seg(campagneId)}/scans",
        json.encodeToString(ScanRecolementBody.serializer(), ScanRecolementBody(code)),
        RecolementCdi.serializer(),
        cle = cle,
    )

suspend fun ApiClient.bilanRecolementCdi(campagneId: String): BilanRecolementCdi =
    get("/cdi/recolements/${ApiClient.seg(campagneId)}/bilan", BilanRecolementCdi.serializer())

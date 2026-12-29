package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

/**
 * « Signaler un harcèlement » (socle 13, D9) : élève, famille et personnel préviennent les référents, anonymement s'ils le
 * veulent. L'accusé de réception ne dit rien de la suite : le serveur ne la montre pas au signalant. Jamais de cache ni
 * d'envoi différé. Sources : `ent-db/src/discipline_d9.rs`. Miroir : `SignalementHarcelement.swift`.
 */
object SignalementHarcelement {
    val MODULE = Module("SIGNALER_HARCELEMENT", "Signaler un harcèlement", 233, "alerte")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.PERSONNEL || c.profil == Profil.ELEVE || c.profil == Profil.FAMILLE
    }

    val NATURES = listOf(
        "harcelement" to "Harcèlement",
        "cyberharcelement" to "Cyberharcèlement",
        "violence_sexiste_sexuelle" to "Violence sexiste ou sexuelle",
        "menace" to "Menace",
        "intimidation" to "Intimidation",
        "sexisme" to "Agissement sexiste",
        "autre" to "Autre atteinte",
    )
    val CADRES = listOf(
        "etablissement" to "Dans l'établissement",
        "internat" to "À l'internat",
        "voyage_nuitee" to "Pendant un voyage avec nuitée",
        "en_ligne" to "En ligne",
        "trajet" to "Sur le trajet",
        "autre" to "Ailleurs",
    )

    const val URGENCE = "En cas de danger immédiat, appelez le 17 ou le 112. Pour le harcèlement entre élèves, le 3018 est gratuit et confidentiel."
    const val MESSAGE_COUPURE = "Le signalement n'est peut-être pas parti. Réessayez : il ne sera pas envoyé deux fois."
    private const val RECIT_MAX = 4000

    fun erreur(nature: String?, cadre: String?, recit: String): String? {
        if (nature == null) return "Choisissez de quoi il s'agit."
        if (cadre == null) return "Indiquez où cela se passe."
        val r = recit.trim()
        val n = r.codePointCount(0, r.length)
        if (n == 0) return "Racontez les faits."
        if (n > RECIT_MAX) return "Récit : $RECIT_MAX caractères au plus."
        return null
    }

    fun intention(c: SaisieSignalement): String = "harcelement:${c.nature}:${c.cadre}:${c.eleveId}:${c.anonyme}:${c.temoin}:${c.recit}"

    fun libelleNature(code: String) = NATURES.firstOrNull { it.first == code }?.second ?: code
}

/** Corps de `POST /discipline/signalements`. */
@Serializable
data class SaisieSignalement(
    val nature: String,
    val cadre: String,
    val recit: String,
    @SerialName("eleve_id") val eleveId: String? = null,
    val anonyme: Boolean = false,
    val temoin: Boolean = false,
)

@Serializable
data class AccuseSignalement(val numero: String, @SerialName("recu_le") val recuLe: String, val texte: String)

@Serializable
data class MonSignalementHarcelement(val numero: String, val nature: String, @SerialName("recu_le") val recuLe: String)

suspend fun ApiClient.signalerHarcelement(corps: SaisieSignalement, cle: String? = null): AccuseSignalement =
    post("/discipline/signalements", json.encodeToString(SaisieSignalement.serializer(), corps), AccuseSignalement.serializer(), cle = cle)

suspend fun ApiClient.mesSignalementsHarcelement(): List<MonSignalementHarcelement> =
    get("/discipline/signalements/miens", ListSerializer(MonSignalementHarcelement.serializer()))

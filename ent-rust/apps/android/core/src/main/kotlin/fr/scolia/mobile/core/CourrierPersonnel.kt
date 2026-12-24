package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

/**
 * « Mon courrier » (documents, socle 7, lot D12) : le personnel du courrier (droit `documents.courrier.gerer`, le seul
 * droit d'action du registre) retrouve les courriers arrivés qui lui sont affectés, les marque « traité » ou « classé »,
 * et voit les courriers en retard de l'établissement. Le serveur décide de tout (affectation, sensibilité C3, droit) ; l'enregistrement d'une arrivée, l'affectation,
 * le scan et les départs restent sur le web (D-003). Les noms de correspondants ne sont jamais gardés hors ligne.
 * Miroir : `CourrierPersonnel.swift`.
 */
object CourrierPersonnel {
    val MODULE = Module("COURRIER", "Mon courrier", 240, "message")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.a(DROIT_GERER) }

    /** Droit de suivre les retards de tout l'établissement (affichage seulement, le serveur juge). */
    const val DROIT_GERER = "documents.courrier.gerer"

    const val MESSAGE_COUPURE = "Le changement n'est peut-être pas parti. Réessayez : il ne sera pas enregistré deux fois."

    enum class Suite(val code: String, val libelle: String, val bouton: String) {
        TRAITE("traite", "Traité", "Marquer traité"),
        CLASSE("classe", "Classé", "Classer"),
    }

    /** `2026-10-05` → `05/10/2026` ; une valeur illisible est rendue telle quelle. */
    fun jour(iso: String): String {
        val p = iso.take(10).split('-')
        return if (p.size == 3 && p.all { it.isNotEmpty() }) "${p[2]}/${p[1]}/${p[0]}" else iso
    }

    /** `A-2026-0001 · Mairie · reçu le 05/10/2026`. */
    fun titre(c: CourrierRecu): String = listOf(c.numero, c.correspondant, "reçu le ${jour(c.dateCourrier)}").filter { it.isNotBlank() }.joinToString(" · ")

    /** Objet, service d'affectation et mention « confidentiel » pour un courrier C3. */
    fun detail(c: CourrierRecu): String =
        listOfNotNull(
            c.objet.takeIf { it.isNotBlank() },
            c.service?.takeIf { it.isNotBlank() }?.let { "service : $it" },
            if (c.sensibilite == "C3") "confidentiel" else null,
        ).joinToString(" · ")

    fun libelleSuite(code: String): String = when (code) {
        "a_traiter" -> "À traiter"
        "traite" -> "Traité"
        "classe" -> "Classé"
        else -> code
    }

    /** Un courrier n'avance jamais en arrière : « à traiter » seulement se change. */
    fun peutChanger(c: CourrierRecu): Boolean = c.suite == "a_traiter"

    fun confirmation(c: CourrierRecu, s: Suite): String =
        "${s.bouton} le courrier ${c.numero} ? Il ne reviendra pas dans « à traiter »."

    /** Clé d'intention : même courrier, même suite, tant que l'issue est incertaine. */
    fun intention(id: String, s: Suite) = "courrier-suite:$id:${s.code}"

    fun corps(s: Suite): String = """{"suite":"${s.code}"}"""

    fun resultat(c: CourrierRecu): String = "Courrier ${c.numero} : ${libelleSuite(c.suite).lowercase()}."
}

// ---------- Courrier (documents, socle 7, lot D12) ----------
// Source : `ent-types/src/documents_courrier.rs` (`CourrierDto`) ; routes de `ent-api/src/documents_courrier.rs`.

/** Une ligne du registre du courrier, telle que la voit son destinataire. */
@Serializable
data class CourrierRecu(
    val id: String,
    /** `arrivee` ou `depart`. */
    val sens: String = "arrivee",
    val numero: String = "",
    @SerialName("date_courrier") val dateCourrier: String,
    val correspondant: String = "",
    val objet: String = "",
    /** `C1`, `C2` ou `C3`. */
    val sensibilite: String = "C2",
    val service: String? = null,
    /** `a_traiter`, `traite` ou `classe`. */
    val suite: String = "a_traiter",
    @SerialName("traite_le") val traiteLe: String? = null,
)

/** Courriers arrivés affectés à moi et encore à traiter. */
suspend fun ApiClient.monCourrier(): List<CourrierRecu> =
    get("/documents/courrier/mon", ListSerializer(CourrierRecu.serializer()))

/** Courriers arrivés « à traiter » depuis trop longtemps (droit `documents.courrier.gerer`). */
suspend fun ApiClient.courriersEnRetard(): List<CourrierRecu> =
    get("/documents/courrier/en-retard", ListSerializer(CourrierRecu.serializer()))

/** Suite donnée à un courrier : traité ou classé. `cle` : même clé tant que l'issue est incertaine. */
suspend fun ApiClient.changerSuiteCourrier(id: String, suite: CourrierPersonnel.Suite, cle: String? = null): CourrierRecu =
    post("/documents/courrier/${ApiClient.seg(id)}/suite", CourrierPersonnel.corps(suite), CourrierRecu.serializer(), cle = cle)

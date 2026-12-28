package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.ResolverStyle

/**
 * « Déclarer un accident » (socle 34) : la saisie sur le vif, là où l'accident a lieu. Le serveur décide de tout (module santé
 * ouvert, droit, élève visible) et garde les versions ; corriger, annuler, déclarer à l'assurance et exporter restent sur le web.
 * Données de santé : jamais de cache hors ligne ni d'envoi différé. Sources : `ent-db/src/sante_accidents.rs`. Miroir : `AccidentEleve.swift`.
 */
object AccidentEleve {
    val MODULE = Module("ACCIDENT_ELEVE", "Déclarer un accident", 231, "aide")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.PERSONNEL && (c.a("sante.registre.saisir") || c.a("sante.premiers_secours") || c.a("sante.module.gerer"))
    }

    val SOINS = listOf(
        "surveillance" to "Surveillance",
        "desinfection_pansement" to "Désinfection, pansement",
        "froid" to "Application de froid",
        "immobilisation" to "Immobilisation",
        "position_attente" to "Mise en position d'attente",
        "appel_15" to "Appel du 15",
        "secours_sur_place" to "Secours venus sur place",
        "aucun" to "Aucun soin",
    )
    val SUITES = listOf(
        "a_preciser" to "À préciser",
        "en_classe" to "Retour en classe",
        "retour_domicile" to "Retour au domicile",
        "medecin" to "Consultation médicale",
        "hopital" to "Hôpital",
    )

    const val RAPPEL = "N'écrivez aucun diagnostic : les faits seulement. En cas d'urgence, appelez d'abord le 15."
    const val SUR_LE_WEB = "La déclaration à l'assurance, les corrections et le registre se suivent sur le web."
    const val ENVOYE = "Accident enregistré au registre."
    const val MESSAGE_COUPURE = "La fiche n'est peut-être pas partie. Réessayez : elle ne sera pas enregistrée deux fois."

    const val DEJA_RECUE = "La fiche avait déjà été reçue au premier envoi : ne la saisissez pas une seconde fois. Vérifiez-la dans le registre, sur le web."
    /** Refus du serveur à un second envoi de la même clé : les réponses de santé ne sont jamais rejouées. */
    const val CODE_DEJA_RECUE = "idempotence.non_rejouable"

    private val PARIS: ZoneId = ZoneId.of("Europe/Paris")
    private val JOUR = DateTimeFormatter.ofPattern("dd/MM/uuuu")
    private val HEURE = DateTimeFormatter.ofPattern("HH:mm")
    private val SAISIE = DateTimeFormatter.ofPattern("dd/MM/uuuu HH:mm").withResolverStyle(ResolverStyle.STRICT)

    fun jour(maintenant: Instant): String = JOUR.format(maintenant.atZone(PARIS))

    fun heure(maintenant: Instant): String = HEURE.format(maintenant.atZone(PARIS))

    /** Instant UTC (ISO) d'une date « 28/12/2026 » et d'une heure « 14:05 » de Paris ; `null` si illisible. */
    fun instant(jour: String, heure: String): String? = runCatching {
        java.time.LocalDateTime.parse("${jour.trim()} ${heure.trim()}", SAISIE).atZone(PARIS).toInstant().toString()
    }.getOrNull()

    private fun longueur(s: String) = s.codePointCount(0, s.length)

    /** Mêmes bornes que le serveur ; `null` si la saisie est bonne. */
    fun erreur(eleveId: String?, jour: String, heure: String, lieu: String, circonstances: String, temoins: String, complement: String, maintenant: Instant): String? {
        if (eleveId == null) return "Choisissez l'élève."
        val quand = instant(jour, heure)?.let(Instant::parse) ?: return "Indiquez la date (JJ/MM/AAAA) et l'heure (HH:MM)."
        if (quand > maintenant.plusSeconds(300)) return "La date de l'accident est dans le futur."
        val l = lieu.trim()
        if (longueur(l) !in 2..120 || l.contains('\n')) return "Lieu : 2 à 120 caractères, sur une ligne."
        if (longueur(circonstances.trim()) !in 5..2000) return "Circonstances : 5 à 2000 caractères."
        if (longueur(temoins) > 500) return "Témoins : 500 caractères au plus."
        if (longueur(complement) > 1000) return "Complément : 1000 caractères au plus."
        return null
    }

    fun intention(c: SaisieAccident): String = "accident:${c.eleveId}:${c.survenuLe}:${c.lieu}|${c.circonstances}|${c.suite}|${c.soins.joinToString(",")}|${c.temoins}|${c.complement}"

    fun nomComplet(e: EleveCherche) = listOfNotNull("${e.prenom} ${e.nom}", e.classe).joinToString(" · ")
}

@Serializable
data class EleveCherche(val id: String, val nom: String, val prenom: String, val classe: String? = null)

/** Corps de `POST /sante/accidents`. La déclaration à l'assurance part toujours « à faire » : elle se suit au bureau. */
@Serializable
data class SaisieAccident(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("survenu_le") val survenuLe: String,
    val lieu: String,
    val circonstances: String,
    val soins: List<String>,
    val temoins: String,
    val suite: String,
    val complement: String,
    val declaration: String,
)

suspend fun ApiClient.chercherEleves(recherche: String): List<EleveCherche> =
    get("/eleves/search?q=${ApiClient.seg(recherche.trim())}", ListSerializer(EleveCherche.serializer()))

/** Rend `true` si la fiche avait déjà été reçue par un premier envoi dont la réponse s'est perdue. */
suspend fun ApiClient.declarerAccident(corps: SaisieAccident, cle: String? = null): Boolean =
    try {
        envoyerSansReponse("POST", "/sante/accidents", json.encodeToString(SaisieAccident.serializer(), corps), cle)
        false
    } catch (e: ErreurApi.Refus) {
        if (e.code != AccidentEleve.CODE_DEJA_RECUE) throw e
        true
    }

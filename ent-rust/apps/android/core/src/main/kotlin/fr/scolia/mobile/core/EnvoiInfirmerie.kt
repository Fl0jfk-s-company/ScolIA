package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Santé (socle 34, lot S2) : envoyer un élève à l'infirmerie, billet de retour ----------
// Sources : `ent-db/src/sante_s2.rs` (`Envoyer`, `EnvoiSuivi`), `ent-api/src/sante_s2.rs`. Le serveur décide de tout (droit
// `sante.envoyer` sur l'élève, module santé actif, infirmerie ouverte, élève pas déjà pris en charge). **Aucun motif** n'est
// demandé ni rendu (donnée de santé) : l'appli ne sait jamais pourquoi l'élève y va ; le suivi de mes envois ne dit « pris en
// charge » qu'au-delà du retour en classe. Lecture directe, aucune copie hors ligne.

@Serializable
data class EnvoiInfirmerieBody(@SerialName("eleve_id") val eleveId: String, val urgent: Boolean = false)

@Serializable
data class EnvoiSuivi(
    @SerialName("mouvement_id") val mouvementId: String,
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("eleve_nom") val eleveNom: String,
    @SerialName("envoye_le") val envoyeLe: String,
    /** `en_route`, `non_arrive`, `retour_en_classe` ou `pris_en_charge`. */
    val statut: String,
    @SerialName("retour_le") val retourLe: String? = null,
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur valide. */
object EnvoiInfirmerie {
    val MODULE = Module("ENVOI_INFIRMERIE", "Envoyer à l'infirmerie", 124, "valide")

    const val ACTION = "sante.envoyer"

    /** Professeurs sur leurs classes, vie scolaire : `sante.envoyer` (la portée par élève est jugée par le serveur). */
    val DECLARATION: DeclarationModule = declarer(MODULE, 14) { c -> c.profil == Profil.PERSONNEL && c.a(ACTION) }

    /** Après une erreur de transport l'issue est incertaine : relire « mes envois » avant de renvoyer. */
    const val MESSAGE_COUPURE = "La connexion a échoué : l'élève n'est peut-être pas parti. Regardez « Mes envois » avant de renvoyer (un second envoi du même élève est refusé), et appelez l'infirmerie si c'est urgent."
    const val MESSAGE_URGENT = "Urgent : l'élève passe en tête de la liste de l'infirmerie. Aucune alerte ne sonne : appelez-la. En cas de danger vital, appelez le 15 ou le 112."

    fun libelleStatut(s: String) = when (s) {
        "en_route" -> "En route vers l'infirmerie"
        "non_arrive" -> "Non arrivé : prévenir la vie scolaire"
        "retour_en_classe" -> "Revenu en classe"
        "pris_en_charge" -> "Pris en charge"
        else -> s
    }

    /** Heure `HH:MM` (heure de l'appareil) ; le texte brut si illisible. */
    fun heure(iso: String, fuseau: java.time.ZoneId = java.time.ZoneId.systemDefault()): String =
        try {
            java.time.OffsetDateTime.parse(iso).atZoneSameInstant(fuseau).toLocalTime().let { "%02d:%02d".format(it.hour, it.minute) }
        } catch (e: Exception) {
            iso
        }

    fun detail(e: EnvoiSuivi): String = buildString {
        append("Envoyé à ").append(heure(e.envoyeLe))
        e.retourLe?.let { append(" · retour à ").append(heure(it)) }
    }

    /** Un élève « non arrivé » ou « en route » demande l'attention : en premier. */
    fun ordonner(l: List<EnvoiSuivi>): List<EnvoiSuivi> =
        l.sortedWith(compareBy<EnvoiSuivi> { rang(it.statut) }.thenByDescending { it.envoyeLe })

    private fun rang(s: String) = when (s) { "non_arrive" -> 0; "en_route" -> 1; else -> 2 }

    fun question(eleve: String, urgent: Boolean) = if (urgent) "Envoyer $eleve à l'infirmerie, en urgence ?" else "Envoyer $eleve à l'infirmerie ?"

    fun info(e: EnvoiSuivi) = "${e.eleveNom} est envoyé à l'infirmerie (${heure(e.envoyeLe)})."

    fun intention(b: EnvoiInfirmerieBody): String = "infirmerie-envoi:${b.eleveId}:${b.urgent}"
}

/** `GET /sante/mouvements/envois` : mes propres envois (billet de retour), sans motif. */
suspend fun ApiClient.mesEnvoisInfirmerie(): List<EnvoiSuivi> =
    get("/sante/mouvements/envois", ListSerializer(EnvoiSuivi.serializer()))

suspend fun ApiClient.envoyerInfirmerie(corps: EnvoiInfirmerieBody, cle: String? = null): EnvoiSuivi =
    post("/sante/mouvements/envois", json.encodeToString(EnvoiInfirmerieBody.serializer(), corps), EnvoiSuivi.serializer(), cle = cle)

package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Préférences de notification (socle 8, D0) ----------
// Sources : `ent-db/src/notifications.rs` (`Preferences`, `EnvoiVu`, `valider`), `ent-api/src/communication_s28.rs`
// (`GET|PUT /notifications/preferences`, `GET /notifications/envois`). Chaque personne règle **les siennes** (jamais celles
// d'un autre) ; le serveur valide. Les envois listés ne montrent ni adresse ni numéro. Le SMS est désactivé par défaut
// (consentement explicite). Les plafonds de l'établissement restent sur le web.

/** `GET|PUT /notifications/preferences`. Heures calmes en minutes depuis minuit, les deux ou aucune. */
@Serializable
data class PreferencesNotif(
    val email: Boolean = true,
    val sms: Boolean = false,
    val push: Boolean = true,
    /** `immediat` ou `quotidien` (résumé unique, e-mail et push seulement). */
    val resume: String = "immediat",
    @SerialName("calme_debut") val calmeDebut: Int? = null,
    @SerialName("calme_fin") val calmeFin: Int? = null,
)

/** Un des quatre sujets (`absences`, `travail`, `argent`, `vie`) ; `personnalise = false` : il suit le réglage général. */
@Serializable
data class LigneNotif(
    val ligne: String,
    val personnalise: Boolean = false,
    val email: Boolean = true,
    val sms: Boolean = false,
    val push: Boolean = true,
    val quotidien: Boolean = false,
)

/** `GET|PUT /notifications/reglages-fins`. */
@Serializable
data class ReglagesFinsNotif(
    @SerialName("calme_we_debut") val calmeWeDebut: Int? = null,
    @SerialName("calme_we_fin") val calmeWeFin: Int? = null,
    val lignes: List<LigneNotif> = emptyList(),
)

/** `GET /notifications/envois` : un envoi récent à moi-même. */
@Serializable
data class EnvoiNotif(
    val id: String,
    val canal: String,
    val kind: String = "",
    val titre: String,
    val statut: String,
    val motif: String? = null,
    @SerialName("planifie_pour") val planifiePour: String,
    @SerialName("traite_le") val traiteLe: String? = null,
)

/** Préférences de notification : canaux, résumé quotidien, heures calmes, derniers envois. Tous les profils. */
val MODULE_NOTIFICATIONS = Module("NOTIFICATIONS", "Mes notifications", 210, "notification")

val declarationNotifications = declarer(MODULE_NOTIFICATIONS) { true }

/** Logique d'écran pure (testée hors Android). Le serveur valide tout de nouveau et reste la référence. */
object Notifications {
    const val MESSAGE_COUPURE = "La connexion a échoué : vos réglages ne sont peut-être pas enregistrés. Rouvrez l'écran pour vérifier, puis recommencez si besoin."
    const val RESUME_IMMEDIAT = "immediat"
    const val RESUME_QUOTIDIEN = "quotidien"

    /** Minutes depuis minuit → `22:30`. */
    fun heure(minutes: Int): String = "%02d:%02d".format(minutes / 60, minutes % 60)

    /** `22:30`, `22h30`, `7:5` refusé : deux chiffres pour les minutes ; `null` si illisible ou hors 00:00–23:59. */
    fun minutes(saisie: String): Int? {
        val t = saisie.trim().replace('h', ':').replace('H', ':')
        val p = t.split(':')
        if (p.size != 2 || p[1].length != 2 || p[0].length !in 1..2) return null
        val h = p[0].toIntOrNull() ?: return null
        val m = p[1].toIntOrNull() ?: return null
        return if (h in 0..23 && m in 0..59) h * 60 + m else null
    }

    /** Erreur de saisie des heures calmes (les deux ou aucune, début différent de fin), `null` si valide. */
    fun erreurCalme(debut: String, fin: String): String? {
        val d = debut.isBlank()
        val f = fin.isBlank()
        if (d && f) return null
        if (d || f) return "Indiquez le début et la fin des heures calmes, ou laissez les deux vides."
        val a = minutes(debut) ?: return "Début des heures calmes illisible (exemple : 22:00)."
        val b = minutes(fin) ?: return "Fin des heures calmes illisible (exemple : 07:00)."
        return if (a == b) "Le début et la fin des heures calmes doivent être différents." else null
    }

    /** Le résumé quotidien ne vaut que pour l'e-mail et le push : sans eux, il n'y a rien à résumer. */
    fun resumeSansEffet(p: PreferencesNotif) = p.resume == RESUME_QUOTIDIEN && !p.email && !p.push

    /** Corps de `PUT` : les heures calmes sont normalisées (`null` si vides). Suppose [erreurCalme] nul. */
    fun corps(email: Boolean, sms: Boolean, push: Boolean, resume: String, debut: String, fin: String) =
        PreferencesNotif(
            email, sms, push, resume,
            calmeDebut = if (debut.isBlank()) null else minutes(debut),
            calmeFin = if (fin.isBlank()) null else minutes(fin),
        )

    fun libelleSujet(code: String) = when (code) {
        "absences" -> "Absences et retards"
        "travail" -> "Notes et travail"
        "argent" -> "Argent et documents"
        else -> "Vie de l'établissement"
    }

    /** Un sujet personnalisé garde au moins un canal. */
    fun sujetSansCanal(r: ReglagesFinsNotif) = r.lignes.any { it.personnalise && !it.email && !it.sms && !it.push }

    fun libelleCanal(c: String) = when (c) {
        "email" -> "E-mail"
        "sms" -> "SMS"
        "push" -> "Notification sur le téléphone"
        else -> c
    }

    /** Statuts du serveur : `en_attente`, `envoi`, `envoye`, `simule`, `echec`, `ignore`, `plafonne`, `regroupe`, `annule`. */
    fun libelleStatut(s: String) = when (s) {
        "en_attente", "envoi" -> "En attente"
        "envoye", "simule" -> "Envoyé"
        "echec" -> "Échec"
        "annule" -> "Annulé"
        "regroupe" -> "Regroupé dans un résumé"
        "ignore", "plafonne" -> "Non envoyé"
        else -> s
    }

    fun libelleEnvoi(e: EnvoiNotif, zone: java.time.ZoneId = java.time.ZoneId.systemDefault()) =
        "${libelleCanal(e.canal)} · ${libelleStatut(e.statut)} · ${Individu.dateHeure(e.traiteLe ?: e.planifiePour, zone)}"

    fun intention(p: PreferencesNotif) = "notif-prefs:${p.email}:${p.sms}:${p.push}:${p.resume}:${p.calmeDebut}:${p.calmeFin}"
}

// ---------- Appels ----------

suspend fun ApiClient.mesPreferencesNotif(): PreferencesNotif =
    get("/notifications/preferences", PreferencesNotif.serializer())

/** Remplace les réglages ; `cle` : même clé pour le même réglage tant que l'issue est incertaine. */
suspend fun ApiClient.definirPreferencesNotif(p: PreferencesNotif, cle: String? = null): PreferencesNotif =
    put("/notifications/preferences", json.encodeToString(PreferencesNotif.serializer(), p), PreferencesNotif.serializer(), cle = cle)

suspend fun ApiClient.mesReglagesFinsNotif(): ReglagesFinsNotif =
    get("/notifications/reglages-fins", ReglagesFinsNotif.serializer())

suspend fun ApiClient.definirReglagesFinsNotif(r: ReglagesFinsNotif, cle: String? = null): ReglagesFinsNotif =
    put("/notifications/reglages-fins", json.encodeToString(ReglagesFinsNotif.serializer(), r), ReglagesFinsNotif.serializer(), cle = cle)

suspend fun ApiClient.mesEnvoisNotif(): List<EnvoiNotif> =
    get("/notifications/envois", ListSerializer(EnvoiNotif.serializer()))

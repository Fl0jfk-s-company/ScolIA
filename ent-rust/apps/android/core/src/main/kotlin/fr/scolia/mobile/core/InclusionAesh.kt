package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Inclusion : accompagnement humain, AESH (socle 35, lot IN4a) ----------
// Sources : `ent-api/src/inclusion_in4a.rs`, `ent-db/src/inclusion_in4a.rs`. Affectation, plages, fin, synthèse ; l'AESH voit
// « mes accompagnés » (`GET /inclusion/mes-accompagnes`, déjà couvert par `Inclusion.kt`) et ses notes. Le serveur juge (gestionnaire,
// affectation en cours) ; santé indirecte : jamais de cache hors ligne.

@Serializable
data class AccompagnementVue(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val prenom: String,
    @SerialName("agent_id") val agentId: String,
    @SerialName("agent_nom") val agentNom: String,
    @SerialName("type_accompagnement") val typeAccompagnement: String,
    @SerialName("minutes_notifiees") val minutesNotifiees: Int = 0,
    val du: String,
    val au: String? = null,
    @SerialName("motif_fin") val motifFin: String? = null,
    val temporaire: Boolean = false,
    val plages: List<PlageAccompagnement> = emptyList(),
    @SerialName("minutes_planifiees") val minutesPlanifiees: Long = 0,
)

@Serializable
data class ConflitPlage(
    @SerialName("jour_semaine") val jourSemaine: Int,
    val debut: String,
    val fin: String,
    @SerialName("autre_accompagnement_id") val autreAccompagnementId: String,
    @SerialName("autre_eleve_nom") val autreEleveNom: String,
    @SerialName("autre_eleve_prenom") val autreElevePrenom: String,
)

@Serializable
data class PlagesDefinies(val accompagnement: AccompagnementVue, val conflits: List<ConflitPlage> = emptyList())

@Serializable
data class SyntheseAccompagnement(
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val prenom: String,
    @SerialName("minutes_notifiees") val minutesNotifiees: Long = 0,
    @SerialName("minutes_planifiees") val minutesPlanifiees: Long = 0,
)

@Serializable
data class AffecterAccompagnantBody(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("agent_id") val agentId: String,
    @SerialName("type_accompagnement") val typeAccompagnement: String,
    @SerialName("minutes_notifiees") val minutesNotifiees: Int,
    val du: String? = null,
    val temporaire: Boolean = false,
)

@Serializable
data class DefinirPlagesBody(val plages: List<PlageAccompagnement>)

@Serializable
data class TerminerAccompagnementBody(val motif: String)

object InclusionAesh {
    val MODULE = Module("INCLUSION_AESH", "Accompagnement AESH", 342, "inclusion")

    /**
     * Gestionnaire (droit `accompagnement.gerer`) ou personnel qui lit les aménagements (référent : le serveur juge) ; l'AESH, à qui aucun
     * droit n'est émis, y retrouve « mes accompagnés » dès que le module « Mes élèves » lui est proposé.
     */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.PERSONNEL && (c.a("accompagnement.gerer") || c.a("amenagements.lire") || Module.AESH in c.dejaVisibles)
    }

    const val INDISPONIBLE = "Information non disponible."
    const val AFFECTE = "Accompagnant affecté."
    const val TERMINE = "Accompagnement terminé."
    const val PLAGES_ENREGISTREES = "Plages enregistrées."
    val TYPES = listOf("individuelle", "mutualisee", "collective")
    val NATURES_PLAGE = listOf("cours", "pause_meridienne")
    val MOTIFS_FIN = listOf("fin_notification", "depart_eleve", "changement_accompagnant", "fin_mission", "autre")

    fun libelleNaturePlage(n: String) = when (n) { "cours" -> "Cours"; "pause_meridienne" -> "Pause méridienne"; else -> n }

    fun libelleMotifFin(m: String) = when (m) {
        "fin_notification" -> "Fin de la notification"
        "depart_eleve" -> "Départ de l'élève"
        "changement_accompagnant" -> "Changement d'accompagnant"
        "fin_mission" -> "Fin de mission"
        "autre" -> "Autre raison"
        else -> m
    }

    private val DATE = Regex("""\d{4}-\d{2}-\d{2}""")
    private val HEURE = Regex("""(\d{1,2})\s*[:hH]\s*(\d{2})?(?::\d{2})?""")

    /** `8:30`, `08h30`, `10 h` ou `08:30:00` donnent `HH:MM:00` ; `null` si ce n'est pas une heure. */
    fun heureServeur(s: String): String? {
        val m = HEURE.matchEntire(s.trim()) ?: return null
        val h = m.groupValues[1].toInt()
        val mn = m.groupValues[2].ifEmpty { "00" }.toInt()
        if (h !in 0..23 || mn !in 0..59) return null
        return "${h.toString().padStart(2, '0')}:${mn.toString().padStart(2, '0')}:00"
    }

    fun dateValide(s: String): Boolean {
        if (!DATE.matches(s.trim())) return false
        val (a, m, j) = s.trim().split("-").map { it.toInt() }
        val bissextile = (a % 4 == 0 && a % 100 != 0) || a % 400 == 0
        val max = when (m) { 2 -> if (bissextile) 29 else 28; 4, 6, 9, 11 -> 30; in 1..12 -> 31; else -> return false }
        return j in 1..max
    }

    /** Plage saisie (jour 1 à 7, heures libres) vers le corps du serveur, ou le message à afficher. */
    fun plage(jour: Int, debut: String, fin: String, nature: String = "cours"): Pair<PlageAccompagnement?, String?> {
        if (jour !in 1..7) return null to "Choisissez le jour."
        val d = heureServeur(debut) ?: return null to "Heure de début invalide (par exemple 8 h 30 ou 08:30)."
        val f = heureServeur(fin) ?: return null to "Heure de fin invalide (par exemple 10 h ou 10:00)."
        if (f <= d) return null to "La fin doit être après le début."
        return PlageAccompagnement(nature, jour, d, f) to null
    }

    /** `null` : recevable. */
    fun erreurAffectation(agentId: String?, type: String?, minutes: String, du: String): String? = when {
        agentId.isNullOrBlank() -> "Choisissez l'accompagnant."
        type == null || type !in TYPES -> "Choisissez le type d'accompagnement."
        minutes.trim().toIntOrNull()?.let { it in 1..3000 } != true -> "Indiquez les minutes notifiées par semaine (1 à 3000)."
        du.isNotBlank() && !dateValide(du) -> "Date de début invalide (AAAA-MM-JJ)."
        else -> null
    }

    fun corpsAffectation(eleveId: String, agentId: String, type: String, minutes: String, du: String, temporaire: Boolean) =
        AffecterAccompagnantBody(eleveId, agentId, type, minutes.trim().toInt(), du.trim().ifBlank { null }, temporaire)

    fun erreurFin(motif: String?): String? = if (motif == null || motif !in MOTIFS_FIN) "Choisissez le motif de fin." else null

    fun enCours(a: AccompagnementVue) = a.au == null

    /** `90` donne `1 h 30` ; `45` donne `45 min`. */
    fun duree(minutes: Long): String {
        val h = minutes / 60
        val m = minutes % 60
        return when {
            h == 0L -> "$m min"
            m == 0L -> "$h h"
            else -> "$h h ${m.toString().padStart(2, '0')}"
        }
    }

    /** « 3 h planifiées sur 5 h notifiées » ; un écart est signalé par le texte, pas seulement par une couleur. */
    fun resume(planifiees: Long, notifiees: Long): String {
        val ecart = notifiees - planifiees
        val suite = when {
            ecart > 0 -> " — il manque ${duree(ecart)} à planifier"
            ecart < 0 -> " — ${duree(-ecart)} de plus que notifié"
            else -> ""
        }
        return "${duree(planifiees)} planifiées sur ${duree(notifiees)} notifiées$suite"
    }

    fun libelleConflit(c: ConflitPlage): String =
        "${Inclusion.libelleJour(c.jourSemaine)} ${Inclusion.heure(c.debut)} à ${Inclusion.heure(c.fin)} : déjà avec ${c.autreElevePrenom} ${c.autreEleveNom}"

    fun periode(a: AccompagnementVue): String =
        if (a.au == null) "depuis le ${a.du}" else "du ${a.du} au ${a.au}"

    fun intentionAffectation(c: AffecterAccompagnantBody) = "aesh-affecter:${c.eleveId}:${c.agentId}:${c.typeAccompagnement}:${c.minutesNotifiees}:${c.du.orEmpty()}:${c.temporaire}"
    fun intentionPlages(id: String, c: DefinirPlagesBody) = "aesh-plages:$id:" + c.plages.joinToString("|") { "${it.nature},${it.jourSemaine},${it.debut},${it.fin}" }
    fun intentionFin(id: String, c: TerminerAccompagnementBody) = "aesh-fin:$id:${c.motif}"
}

// ---------- Appels ----------

suspend fun ApiClient.accompagnements(eleveId: String? = null, clos: Boolean = false): List<AccompagnementVue> {
    val q = listOfNotNull(eleveId?.let { "eleve=${ApiClient.q(it)}" }, if (clos) "clos=true" else null).joinToString("&")
    return get("/inclusion/accompagnements" + if (q.isEmpty()) "" else "?$q", ListSerializer(AccompagnementVue.serializer()))
}

suspend fun ApiClient.affecterAccompagnant(corps: AffecterAccompagnantBody, cle: String? = null): AccompagnementVue =
    post("/inclusion/accompagnements", json.encodeToString(AffecterAccompagnantBody.serializer(), corps), AccompagnementVue.serializer(), cle = cle)

suspend fun ApiClient.definirPlages(id: String, corps: DefinirPlagesBody, cle: String? = null): PlagesDefinies =
    post("/inclusion/accompagnements/${ApiClient.seg(id)}/plages", json.encodeToString(DefinirPlagesBody.serializer(), corps), PlagesDefinies.serializer(), cle = cle)

suspend fun ApiClient.terminerAccompagnement(id: String, corps: TerminerAccompagnementBody, cle: String? = null) {
    postSansReponse("/inclusion/accompagnements/${ApiClient.seg(id)}/fin", json.encodeToString(TerminerAccompagnementBody.serializer(), corps), cle)
}

suspend fun ApiClient.syntheseAccompagnements(): List<SyntheseAccompagnement> =
    get("/inclusion/accompagnement-synthese", ListSerializer(SyntheseAccompagnement.serializer()))

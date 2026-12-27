package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.MapSerializer
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.json.Json

// ---------- Discipline (socle 13, lot D11) : appel de retenue du surveillant (DIS-144, DIS-154) ----------
// Sources : `ent-api/src/discipline_d2.rs` (planning, liste, pointer, clore), `ent-types/src/discipline_d2.rs`. La liste du
// surveillant ne porte ni motif ni donneur (R-DS5) : l'appli ne les connaît jamais. Le serveur décide qui voit quelle séance
// (vie scolaire : tout ; surveillant : ses séances) et refuse un pointage hors séance. Une absence à une retenue n'est pas
// une absence d'assiduité. Listes lues en direct, sans copie hors ligne ;
// seuls les pointages non envoyés (identifiants de punition et présence, aucun nom) sont gardés chiffrés jusqu'à minuit.

@Serializable
data class SeanceRetenue(
    val id: String,
    val jour: String,
    @SerialName("heure_debut") val heureDebut: String,
    @SerialName("heure_fin") val heureFin: String,
    val lieu: String? = null,
    val capacite: Int = 0,
    val affectes: Long = 0,
    /** `planifiee`, `tenue` ou `annulee`. */
    val etat: String,
)

@Serializable
data class LigneRetenue(
    @SerialName("affectation_id") val affectationId: String,
    @SerialName("punition_id") val punitionId: String,
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("eleve_nom") val eleveNom: String,
    val classe: String? = null,
    val travail: String? = null,
    @SerialName("duree_minutes") val dureeMinutes: Int? = null,
    /** Déjà pointée : `present`, `retard`, `absent` ou `excuse`. */
    val presence: String? = null,
    @SerialName("travail_rendu") val travailRendu: Boolean? = null,
)

@Serializable
data class ListeRetenue(val seance: SeanceRetenue, val lignes: List<LigneRetenue> = emptyList())

@Serializable
data class PointageRetenue(
    @SerialName("punition_id") val punitionId: String,
    val presence: String,
    @SerialName("travail_rendu") val travailRendu: Boolean? = null,
)

@Serializable
data class PointerRetenueBody(val lignes: List<PointageRetenue>)

object RetenuesAed {
    val MODULE = Module("RETENUES_AED", "Retenues", 126, "valide")

    /** Vie scolaire (`discipline.retenues.gerer`) ou donneur de punitions ; un surveillant désigné voit ses séances (jugé par le serveur). */
    val DECLARATION: DeclarationModule = declarer(MODULE, 14) { c ->
        c.profil == Profil.PERSONNEL && (c.a("discipline.retenues.gerer") || c.a("punitions.donner"))
    }

    val PRESENCES = listOf("present", "retard", "absent", "excuse")

    /** Jours à charger : aujourd'hui et les 6 suivants (le serveur plafonne la période à 31 jours). */
    const val JOURS = 7L

    fun libellePresence(p: String) = when (p) {
        "present" -> "Présent"
        "retard" -> "En retard"
        "absent" -> "Absent"
        "excuse" -> "Excusé"
        else -> p
    }

    fun libelleEtat(e: String) = when (e) {
        "planifiee" -> "Planifiée"
        "tenue" -> "Tenue"
        "annulee" -> "Annulée"
        else -> e
    }

    /** `HH:MM:SS` du serveur → `HH:MM`. */
    fun hm(h: String) = h.take(5)

    fun titre(s: SeanceRetenue) = "${s.jour} · ${hm(s.heureDebut)}–${hm(s.heureFin)}" + (s.lieu?.let { " · $it" } ?: "")

    fun detailSeance(s: SeanceRetenue) = "${libelleEtat(s.etat)} · ${s.affectes} élève(s) sur ${s.capacite}"

    /** Les séances à venir ou tenues par ordre chronologique ; les annulées en dernier. */
    fun ordonner(l: List<SeanceRetenue>): List<SeanceRetenue> =
        l.sortedWith(compareBy({ it.etat == "annulee" }, { it.jour }, { it.heureDebut }, { it.id }))

    /** Séance sur laquelle on peut pointer : planifiée seulement (le serveur juge le reste). */
    fun pointable(s: SeanceRetenue) = s.etat == "planifiee"

    /** Pointage à envoyer : seulement les élèves choisis, un travail rendu n'a de sens que pour un élève venu. */
    fun corps(choix: Map<String, String>, travail: Map<String, Boolean>): PointerRetenueBody? {
        val lignes = choix.entries
            .filter { it.value in PRESENCES }
            .sortedBy { it.key }
            .map { (p, pr) -> PointageRetenue(p, pr, if (pr == "present" || pr == "retard") travail[p] else null) }
        return if (lignes.isEmpty()) null else PointerRetenueBody(lignes)
    }

    /** Élèves de la liste sans pointage (ni déjà enregistré ni choisi à l'écran). */
    fun restants(l: ListeRetenue, choix: Map<String, String>): List<LigneRetenue> =
        l.lignes.filter { it.presence == null && choix[it.punitionId] == null }

    /** La clôture exige que tous les élèves soient déjà pointés (enregistrés), pas seulement choisis à l'écran. */
    fun peutClore(l: ListeRetenue): Boolean = l.lignes.all { it.presence != null }

    /** Le pointage est définitif : un élève déjà pointé n'offre plus de choix. */
    fun choisissable(l: LigneRetenue): Boolean = l.presence == null

    fun questionPointer(n: Int) = if (n == 1) "Enregistrer l'appel de 1 élève ?" else "Enregistrer l'appel de $n élèves ?"
    const val QUESTION_CLORE = "Clore la séance ? Tous les élèves sont pointés ; la séance ne sera plus modifiable."
    const val INFO_CLORE = "Pointez et enregistrez tous les élèves avant de clore la séance."
    const val MESSAGE_COUPURE = "La connexion a échoué : l'appel n'est peut-être pas enregistré. Rouvrez la séance pour voir ce qui est pointé avant de recommencer."
    const val INFO_ABSENCE = "Une absence à une retenue n'est pas une absence d'assiduité : la vie scolaire décide de la suite."

    fun intentionPointer(id: String, b: PointerRetenueBody) = "retenue-pointer:$id:" + b.lignes.joinToString(",") { "${it.punitionId}=${it.presence}/${it.travailRendu}" }
    fun intentionClore(id: String) = "retenue-clore:$id"
}

suspend fun ApiClient.seancesRetenue(du: String, au: String): List<SeanceRetenue> =
    get("/discipline/retenues/seances?du=${ApiClient.q(du)}&au=${ApiClient.q(au)}", ListSerializer(SeanceRetenue.serializer()))

suspend fun ApiClient.listeRetenue(id: String): ListeRetenue =
    get("/discipline/retenues/seances/${ApiClient.seg(id)}", ListeRetenue.serializer())

suspend fun ApiClient.pointerRetenue(id: String, corps: PointerRetenueBody, cle: String? = null) {
    postSansReponse("/discipline/retenues/seances/${ApiClient.seg(id)}/pointer", json.encodeToString(PointerRetenueBody.serializer(), corps), cle)
}

suspend fun ApiClient.clorePointageRetenue(id: String, cle: String? = null) {
    postSansReponse("/discipline/retenues/seances/${ApiClient.seg(id)}/clore", "{}", cle)
}

// ---------- Appel de retenue hors ligne ----------

/** Résultat d'un envoi : envoyés, déjà enregistrés autrement (non réécrits), abandonnés (élève retiré, séance close). */
data class BilanRetenue(val envoyes: Int, val dejaPointes: Int, val abandonnes: Int)

/** Pointages de retenue pris sans réseau. La persistance chiffrée est celle de l'application, effacée à minuit et à la fin de session. */
class JournalRetenue {
    private val seances = LinkedHashMap<String, LinkedHashMap<String, PointageRetenue>>()

    fun noter(seanceId: String, corps: PointerRetenueBody) {
        val s = seances.getOrPut(seanceId) { LinkedHashMap() }
        corps.lignes.forEach { s[it.punitionId] = it }
    }

    fun enAttente(seanceId: String): List<PointageRetenue> = seances[seanceId]?.values?.toList().orEmpty()

    fun seancesEnAttente(): List<String> = seances.keys.toList()

    fun nbEnAttente(): Int = seances.values.sumOf { it.size }

    fun toutEffacer() = seances.clear()

    fun exporter(): String = json.encodeToString(forme, seances.mapValues { it.value.values.toList() })

    fun importer(texte: String) {
        seances.clear()
        json.decodeFromString(forme, texte).forEach { (id, l) -> if (l.isNotEmpty()) noter(id, PointerRetenueBody(l)) }
    }

    /**
     * Relit la séance puis n'envoie que les élèves encore sans pointage : un pointage est définitif, rien n'est réécrit et un
     * envoi dont la réponse s'est perdue n'est pas compté deux fois. Une erreur laisse le journal intact.
     */
    suspend fun envoyer(seanceId: String, lire: suspend (String) -> ListeRetenue, pointer: suspend (String, PointerRetenueBody) -> Unit): BilanRetenue {
        val attente = enAttente(seanceId)
        if (attente.isEmpty()) return BilanRetenue(0, 0, 0)
        val liste = lire(seanceId)
        val presences = liste.lignes.associate { it.punitionId to it.presence }
        val ouverte = RetenuesAed.pointable(liste.seance)
        val aEnvoyer = attente.filter { ouverte && it.punitionId in presences && presences[it.punitionId] == null }
        if (aEnvoyer.isNotEmpty()) pointer(seanceId, PointerRetenueBody(aEnvoyer))
        val autrement = attente.count { presences[it.punitionId] != null && presences[it.punitionId] != it.presence }
        val dejaPareil = attente.count { presences[it.punitionId] == it.presence }
        attente.forEach { seances[seanceId]?.remove(it.punitionId) }
        if (seances[seanceId]?.isEmpty() == true) seances.remove(seanceId)
        return BilanRetenue(aEnvoyer.size, autrement, attente.size - aEnvoyer.size - autrement - dejaPareil)
    }

    companion object {
        const val GARDE = "Pas de réseau : le pointage est gardé sur le téléphone (jusqu'à minuit), à envoyer au retour du réseau."

        fun libelleEnAttente(n: Int) = if (n == 1) "1 pointage de retenue non envoyé." else "$n pointages de retenue non envoyés."

        fun libelleBilan(b: BilanRetenue): String = buildList {
            add(if (b.envoyes == 1) "1 pointage envoyé" else "${b.envoyes} pointages envoyés")
            if (b.dejaPointes > 0) add("${b.dejaPointes} déjà pointé(s) autrement, non réécrit(s) : voyez la vie scolaire")
            if (b.abandonnes > 0) add("${b.abandonnes} abandonné(s) (élève retiré ou séance close) : prévenez la vie scolaire")
        }.joinToString(", ") + "."

        private val json = Json { ignoreUnknownKeys = true }
        private val forme = MapSerializer(String.serializer(), ListSerializer(PointageRetenue.serializer()))
    }
}

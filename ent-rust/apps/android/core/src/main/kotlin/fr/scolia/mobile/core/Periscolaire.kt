package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Périscolaire et transports (socle 43, lots P0 et T0) ----------
// Source : `ent-types/src/periscolaire.rs`. Le serveur décide de tout (places, liste d'attente, droits, cloisonnement) ;
// l'appli ne fait que le quotidien : l'appel d'une séance d'activité et « qui monte à quel arrêt ». Créer une
// activité, inscrire, abonner et importer restent sur le web (D-003).

@Serializable
data class ActivitePeriscolaire(
    val id: String,
    val code: String,
    val libelle: String,
    val nature: String,
    val places: Int? = null,
    val inscrits: Int = 0,
    @SerialName("en_attente") val enAttente: Int = 0,
    /** Jours ISO : 1 = lundi … 7 = dimanche. */
    val jours: List<Int> = emptyList(),
    /** `HH:MM:SS`. */
    @SerialName("heure_debut") val heureDebut: String,
    @SerialName("heure_fin") val heureFin: String,
    val du: String,
    val au: String,
    /** `brouillon`, `ouverte`, `close`, `annulee`. */
    val etat: String,
)

@Serializable
data class SeanceActivite(
    val id: String,
    @SerialName("activite_id") val activiteId: String,
    val jour: String,
    /** `prevue`, `tenue`, `annulee`. */
    val etat: String,
    @SerialName("annulation_motif") val annulationMotif: String? = null,
)

@Serializable
data class InscriptionActivite(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    /** `inscrit`, `attente`, `attente_autorisation`. */
    val etat: String,
    @SerialName("eleve_libelle") val eleveLibelle: String = "",
    /** Absence ou départ annoncé par la famille (l'élève reste attendu). */
    val annonce: String? = null,
)

@Serializable
data class PresenceActivite(
    @SerialName("eleve_id") val eleveId: String,
    /** `present`, `absent`, `excuse`. */
    val statut: String,
    @SerialName("eleve_libelle") val eleveLibelle: String = "",
)

@Serializable
data class AppelActivite(val seance: SeanceActivite, val presences: List<PresenceActivite> = emptyList())

/** Corps de `POST /periscolaire/seances/{id}/appel`. */
@Serializable
data class LigneAppelActivite(@SerialName("eleve_id") val eleveId: String, val statut: String)

@Serializable
data class AppelActiviteBody(val presences: List<LigneAppelActivite>)

@Serializable
data class ArretTransport(
    val id: String,
    val ordre: Int,
    val libelle: String,
    @SerialName("heure_matin") val heureMatin: String? = null,
    @SerialName("heure_soir") val heureSoir: String? = null,
)

@Serializable
data class LigneTransport(
    val id: String,
    val code: String,
    val libelle: String,
    val organisateur: String,
    val arrets: List<ArretTransport> = emptyList(),
    val abonnes: Int = 0,
)

@Serializable
data class MonteeTransport(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("abonnement_id") val abonnementId: String,
    @SerialName("arret_montee_id") val arretMonteeId: String,
    @SerialName("arret_descente_id") val arretDescenteId: String,
    @SerialName("eleve_libelle") val eleveLibelle: String = "",
)

suspend fun ApiClient.activitesPeriscolaires(): List<ActivitePeriscolaire> =
    get("/periscolaire/activites", ListSerializer(ActivitePeriscolaire.serializer()))

suspend fun ApiClient.seancesActivite(activiteId: String): List<SeanceActivite> =
    get("/periscolaire/activites/${ApiClient.seg(activiteId)}/seances", ListSerializer(SeanceActivite.serializer()))

suspend fun ApiClient.inscriptionsActivite(activiteId: String): List<InscriptionActivite> =
    get("/periscolaire/activites/${ApiClient.seg(activiteId)}/inscriptions", ListSerializer(InscriptionActivite.serializer()))

/** La liste proposée à l'appel (grille du jour et présences exceptionnelles) : le serveur la compose. */
suspend fun ApiClient.attendusSeance(seanceId: String): List<InscriptionActivite> =
    get("/periscolaire/seances/${ApiClient.seg(seanceId)}/attendus", ListSerializer(InscriptionActivite.serializer()))

suspend fun ApiClient.appelActivite(seanceId: String): AppelActivite =
    get("/periscolaire/seances/${ApiClient.seg(seanceId)}/appel", AppelActivite.serializer())

/** L'appel est rejouable (correction) : la clé d'idempotence évite seulement le doublon d'un envoi coupé. */
suspend fun ApiClient.faireAppelActivite(seanceId: String, corps: AppelActiviteBody, cle: String? = null): AppelActivite =
    post(
        "/periscolaire/seances/${ApiClient.seg(seanceId)}/appel",
        json.encodeToString(AppelActiviteBody.serializer(), corps),
        AppelActivite.serializer(),
        cle = cle,
    )

suspend fun ApiClient.lignesTransport(): List<LigneTransport> =
    get("/transports/lignes", ListSerializer(LigneTransport.serializer()))

suspend fun ApiClient.monteesTransport(ligneId: String, jour: String, arretId: String? = null): List<MonteeTransport> =
    get(
        "/transports/lignes/${ApiClient.seg(ligneId)}/montees?jour=${ApiClient.q(jour)}" + (arretId?.let { "&arret_id=${ApiClient.q(it)}" } ?: ""),
        ListSerializer(MonteeTransport.serializer()),
    )

// ---------- Famille (lot P1) : `GET /famille/periscolaire/activites` et `/calendrier` ----------

@Serializable
data class ActiviteFamille(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("eleve_libelle") val eleveLibelle: String = "",
    val activite: ActivitePeriscolaire,
    @SerialName("inscription_id") val inscriptionId: String? = null,
    /** `inscrit`, `attente`, `attente_autorisation`, `proposee` ; absent = pas inscrit. */
    @SerialName("inscription_etat") val inscriptionEtat: String? = null,
)

@Serializable
data class SeanceFamille(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("eleve_libelle") val eleveLibelle: String = "",
    @SerialName("activite_libelle") val activiteLibelle: String,
    val jour: String,
    @SerialName("heure_debut") val heureDebut: String,
    @SerialName("heure_fin") val heureFin: String,
    /** `prevue` ou `annulee`. */
    val etat: String,
    @SerialName("seance_id") val seanceId: String = "",
    @SerialName("absent_annonce") val absentAnnonce: Boolean = false,
    /** Départ anticipé annoncé (`HH:MM:SS`). */
    @SerialName("depart_annonce") val departAnnonce: String? = null,
)

/** Corps de `POST /famille/periscolaire/seances/{id}/depart`. */
@Serializable
data class DepartAnnonceBody(
    @SerialName("eleve_id") val eleveId: String,
    val heure: String? = null,
    val avec: String? = null,
    val retirer: Boolean = false,
)

@Serializable
data class AbsenceFamilleBody(@SerialName("eleve_id") val eleveId: String, val absent: Boolean)

/** Un avis de car du jour, visible de toutes les familles. */
@Serializable
data class EtatTransport(
    @SerialName("ligne_libelle") val ligneLibelle: String,
    val nature: String,
    @SerialName("retard_minutes") val retardMinutes: Int? = null,
)

fun libellePerturbation(e: EtatTransport): String = when (e.nature) {
    "annulee" -> "annulée"
    "retard" -> "retard d'environ ${e.retardMinutes ?: 0} min"
    "greve" -> "perturbée par une grève"
    "intemperies" -> "perturbée par les intempéries"
    "deviation" -> "déviée"
    else -> "perturbation"
}

suspend fun ApiClient.etatTransports(): List<EtatTransport> =
    get("/famille/transports/jour", ListSerializer(EtatTransport.serializer()))

@Serializable
data class DemandeInscriptionBody(@SerialName("eleve_id") val eleveId: String)

suspend fun ApiClient.activitesFamille(): List<ActiviteFamille> =
    get("/famille/periscolaire/activites", ListSerializer(ActiviteFamille.serializer()))

suspend fun ApiClient.calendrierPeriscolaire(): List<SeanceFamille> =
    get("/famille/periscolaire/calendrier", ListSerializer(SeanceFamille.serializer()))

suspend fun ApiClient.annoncerAbsencePeriscolaire(seanceId: String, corps: AbsenceFamilleBody, cle: String? = null) =
    envoyerSansReponse("POST", "/famille/periscolaire/seances/${ApiClient.seg(seanceId)}/absence", json.encodeToString(AbsenceFamilleBody.serializer(), corps), cle = cle)

suspend fun ApiClient.annoncerDepartPeriscolaire(seanceId: String, corps: DepartAnnonceBody, cle: String? = null) =
    envoyerSansReponse("POST", "/famille/periscolaire/seances/${ApiClient.seg(seanceId)}/depart", json.encodeToString(DepartAnnonceBody.serializer(), corps), cle = cle)

suspend fun ApiClient.demanderInscription(activiteId: String, eleveId: String, cle: String? = null): InscriptionActivite =
    post(
        "/famille/periscolaire/activites/${ApiClient.seg(activiteId)}/inscription",
        json.encodeToString(DemandeInscriptionBody.serializer(), DemandeInscriptionBody(eleveId)),
        InscriptionActivite.serializer(),
        cle = cle,
    )

/** La famille prend la place proposée (43 PS7) ; le serveur refuse si le délai est passé. */
suspend fun ApiClient.accepterPlaceFamille(inscriptionId: String, cle: String? = null) =
    envoyerSansReponse("POST", "/famille/periscolaire/inscriptions/${ApiClient.seg(inscriptionId)}/accepter", "{}", cle = cle)

suspend fun ApiClient.retirerInscriptionFamille(inscriptionId: String, cle: String? = null): InscriptionActivite =
    post("/famille/periscolaire/inscriptions/${ApiClient.seg(inscriptionId)}/retrait", "{}", InscriptionActivite.serializer(), cle = cle)

// ---------- Remise en fin d'activité (P2) ----------

@Serializable
data class PersonneHabilitee(
    @SerialName("personne_id") val personneId: String,
    val nom: String,
    val prenom: String? = null,
    val relation: String,
)

@Serializable
data class RemiseBody(@SerialName("eleve_id") val eleveId: String, @SerialName("personne_id") val personneId: String)

@Serializable
data class RemisePeriscolaire(
    val id: String,
    @SerialName("personne_id") val personneId: String,
    val relation: String,
)

suspend fun ApiClient.personnesHabilitees(seanceId: String, eleveId: String): List<PersonneHabilitee> =
    get("/periscolaire/seances/${ApiClient.seg(seanceId)}/remise/${ApiClient.seg(eleveId)}", ListSerializer(PersonneHabilitee.serializer()))

suspend fun ApiClient.remettreEleve(seanceId: String, corps: RemiseBody, cle: String? = null): RemisePeriscolaire =
    post(
        "/periscolaire/seances/${ApiClient.seg(seanceId)}/remise",
        json.encodeToString(RemiseBody.serializer(), corps),
        RemisePeriscolaire.serializer(),
        cle = cle,
    )

// ---------- Perturbations du jour (T1) ----------

@Serializable
data class PerturbationTransport(
    @SerialName("ligne_libelle") val ligneLibelle: String,
    val nature: String,
    @SerialName("retard_minutes") val retardMinutes: Int? = null,
    @SerialName("eleves_concernes") val elevesConcernes: Long = 0,
)

suspend fun ApiClient.perturbationsTransport(): List<PerturbationTransport> =
    get("/transports/perturbations", ListSerializer(PerturbationTransport.serializer()))

object PerturbationsTransport {
    fun libelle(p: PerturbationTransport): String {
        val quoi = when (p.nature) {
            "annulee" -> "ligne annulée"
            "retard" -> "retard d'environ ${p.retardMinutes ?: 0} min"
            "greve" -> "grève"
            "intemperies" -> "intempéries"
            "deviation" -> "déviation"
            else -> "perturbation"
        }
        return "${p.ligneLibelle} : $quoi (${p.elevesConcernes} élève${if (p.elevesConcernes > 1) "s" else ""})"
    }
}

object PeriscolaireRemise {
    fun libelle(p: PersonneHabilitee): String = "${p.prenom.orEmpty()} ${p.nom}".trim() + " (${p.relation})"
    fun intention(seanceId: String, corps: RemiseBody): String = "per-remise:$seanceId:${corps.eleveId}"
    const val AUCUNE = "Personne n'est habilité à reprendre l'enfant aujourd'hui. Prévenez la direction."
}

object PeriscolaireFamille {
    fun inscrit(a: ActiviteFamille): Boolean = a.inscriptionEtat in setOf("inscrit", "attente", "attente_autorisation", "proposee")

    fun libelleEtat(etat: String?): String = when (etat) {
        "inscrit" -> "Inscrit"
        "attente" -> "Liste d'attente"
        "proposee" -> "Une place vous est proposée"
        "attente_autorisation" -> "En attente d'autorisation"
        else -> "Non inscrit"
    }

    fun intentionInscription(activiteId: String, eleveId: String): String = "per-inscr:$activiteId:$eleveId"

    fun libelleSeance(s: SeanceFamille): String =
        "${s.eleveLibelle} · ${s.activiteLibelle} · ${s.heureDebut.take(5)}–${s.heureFin.take(5)}" +
            if (s.etat == "annulee") " · ANNULÉE" else ""
}

/** Logique d'écran pure, testée hors Android. Aucune règle métier : le serveur valide l'appel (inscrits, séance). */
object Periscolaire {
    const val PRESENT = "present"
    const val ABSENT = "absent"
    const val EXCUSE = "excuse"
    val STATUTS = listOf(PRESENT, ABSENT, EXCUSE)

    /** Séances qu'on peut appeler : passées ou du jour, non annulées, la plus récente d'abord, 14 au plus. */
    fun seancesAAppeler(seances: List<SeanceActivite>, aujourdhui: String): List<SeanceActivite> =
        seances.filter { it.etat != "annulee" && it.jour <= aujourdhui }.sortedByDescending { it.jour }.take(14)

    fun libelleStatut(statut: String): String = when (statut) {
        PRESENT -> "Présent"
        ABSENT -> "Absent"
        EXCUSE -> "Excusé"
        else -> "?"
    }

    fun libelleEtatSeance(s: SeanceActivite): String = when (s.etat) {
        "tenue" -> "Appel fait"
        "annulee" -> "Annulée"
        else -> "À appeler"
    }

    /** Statuts de départ : ceux de l'appel déjà fait, sinon tout le monde présent (le professeur décoche les absents). */
    fun statutsInitiaux(inscrits: List<InscriptionActivite>, appel: AppelActivite): Map<String, String> {
        val deja = appel.presences.associate { it.eleveId to it.statut }
        return inscrits.filter { it.etat == "inscrit" }.associate { it.eleveId to (deja[it.eleveId] ?: PRESENT) }
    }

    /** Les inscrits, dans l'ordre alphabétique des libellés, les plus utiles à l'appel. */
    fun inscritsAppeles(inscrits: List<InscriptionActivite>): List<InscriptionActivite> =
        inscrits.filter { it.etat == "inscrit" }.sortedBy { it.eleveLibelle.lowercase() }

    fun corpsAppel(statuts: Map<String, String>): AppelActiviteBody =
        AppelActiviteBody(statuts.entries.sortedBy { it.key }.map { LigneAppelActivite(it.key, it.value) })

    /** Même appel, même intention : un envoi rejoué après une coupure reprend la clé d'idempotence. */
    fun intention(seanceId: String, corps: AppelActiviteBody): String =
        "appel-activite:$seanceId:" + corps.presences.joinToString(",") { "${it.eleveId}=${it.statut}" }

    fun resume(statuts: Map<String, String>): String {
        val p = statuts.values.count { it == PRESENT }
        val a = statuts.values.count { it == ABSENT }
        val e = statuts.values.count { it == EXCUSE }
        return "$p présent${if (p > 1) "s" else ""}, $a absent${if (a > 1) "s" else ""}, $e excusé${if (e > 1) "s" else ""}"
    }

    private val NOMS_JOURS = listOf("lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche")

    fun libelleJours(jours: List<Int>): String =
        jours.distinct().sorted().mapNotNull { NOMS_JOURS.getOrNull(it - 1) }.joinToString(", ").replaceFirstChar { it.uppercase() }

    fun heureCourte(h: String?): String = h?.take(5).orEmpty()

    fun phraseHoraire(a: ActivitePeriscolaire): String =
        "${libelleJours(a.jours)}, de ${heureCourte(a.heureDebut)} à ${heureCourte(a.heureFin)}"

    fun phraseEffectif(a: ActivitePeriscolaire): String {
        val base = a.places?.let { "${a.inscrits} sur $it" } ?: "${a.inscrits} inscrit${if (a.inscrits > 1) "s" else ""}"
        return if (a.enAttente > 0) "$base (${a.enAttente} en attente)" else base
    }

    /** Activités sur lesquelles un appel a un sens : inscriptions ouvertes ou closes (pas brouillon ni annulée). */
    fun activitesAppelables(l: List<ActivitePeriscolaire>): List<ActivitePeriscolaire> =
        l.filter { it.etat == "ouverte" || it.etat == "close" }.sortedBy { it.libelle.lowercase() }

    /** « Mairie → Collège » depuis les identifiants d'arrêts de la ligne. */
    fun trajet(m: MonteeTransport, ligne: LigneTransport): String {
        fun nom(id: String) = ligne.arrets.firstOrNull { it.id == id }?.libelle ?: "?"
        return "${nom(m.arretMonteeId)} → ${nom(m.arretDescenteId)}"
    }

    /** Élèves qui montent, regroupés par arrêt de montée dans l'ordre du trajet. */
    fun parArret(montees: List<MonteeTransport>, ligne: LigneTransport): List<Pair<ArretTransport, List<MonteeTransport>>> =
        ligne.arrets.sortedBy { it.ordre }.mapNotNull { a ->
            val l = montees.filter { it.arretMonteeId == a.id }.sortedBy { it.eleveLibelle.lowercase() }
            if (l.isEmpty()) null else a to l
        }
}

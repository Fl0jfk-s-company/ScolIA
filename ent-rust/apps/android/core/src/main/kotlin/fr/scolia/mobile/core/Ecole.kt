package fr.scolia.mobile.core

import fr.scolia.mobile.core.Profil.PERSONNEL
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.nullable

// ---------- Premier degré (socle 50, lot E50-8) : l'appel de l'école, le cahier journal, le livret et l'équipe de classe ----------
// Sources : `ent-types/src/ecole.rs` (appel), `ent-db/src/ecole_e1.rs` (appel), `ecole_e2.rs` (cahier journal), `ecole_e3.rs` (livret),
// `ecole_e5.rs` (équipe) ; routes `/ecoles/*` et, pour les classes et les noms des élèves, `/referentiel/mes-classes` et
// `/referentiel/classes/{id}`. Conception : `docs/socles/50_PREMIER_DEGRE.md`. Le serveur décide de tout : droits, portée « ma classe »,
// élèves attendus, jours de classe, clôture, visa. L'appli ne code aucune règle métier, elle présente et envoie.
// Sur le web (D-003) : profil d'école, export ONDE, liste communale, affectation de l'équipe, réouverture après visa du directeur.

/** Une classe du professeur (`GET /referentiel/mes-classes`). */
@Serializable
data class ClasseEcole(
    val id: String,
    @SerialName("annee_id") val anneeId: String,
    val code: String,
    val libelle: String = "",
    val niveau: String? = null,
    val effectif: Long = 0,
)

/** Un élève de la classe (nom pour l'appel et le livret). */
@Serializable
data class EleveClasseEcole(
    val id: String,
    val nom: String,
    val prenom: String,
    val status: String = "",
)

/** `GET /referentiel/classes/{id}` : seul le contenu utile au premier degré est lu. */
@Serializable
data class ClasseDetailEcole(
    val classe: ClasseEcole,
    val jour: String = "",
    val eleves: List<EleveClasseEcole> = emptyList(),
)

/** Ligne d'un appel de demi-journée. */
@Serializable
data class LigneAppelEcole(
    @SerialName("eleve_id") val eleveId: String,
    /** `present`, `absent` ou `retard`. */
    val statut: String,
    @SerialName("heure_arrivee") val heureArrivee: String? = null,
    val motif: String = "inconnu",
)

/** Appel d'une classe pour une demi-journée : lignes saisies et élèves attendus. */
@Serializable
data class AppelEcole(
    val id: String,
    @SerialName("classe_id") val classeId: String,
    val jour: String,
    @SerialName("demi_journee") val demiJournee: String,
    val cloture: Boolean = false,
    val lignes: List<LigneAppelEcole> = emptyList(),
    val attendus: List<String> = emptyList(),
)

/** Ligne envoyée à `POST /ecoles/appels/{id}/lignes`. */
@Serializable
data class LigneAppelEcoleSaisie(
    @SerialName("eleve_id") val eleveId: String,
    val statut: String,
    @SerialName("heure_arrivee") val heureArrivee: String? = null,
    val motif: String? = null,
)

@Serializable
data class OuvrirAppelEcoleBody(
    @SerialName("classe_id") val classeId: String,
    val jour: String,
    @SerialName("demi_journee") val demiJournee: String,
)

@Serializable
data class SaisirAppelEcoleBody(val lignes: List<LigneAppelEcoleSaisie>)

@Serializable
data class RouvrirAppelEcoleBody(val motif: String)

/** Entrée d'une page du cahier journal. */
@Serializable
data class EntreeCahierJournal(
    val rang: Int = 0,
    @SerialName("demi_journee") val demiJournee: String,
    val domaine: String,
    val contenu: String,
)

/** Page du cahier journal d'une classe pour un jour (`GET` rend `null` tant qu'aucune page n'existe). */
@Serializable
data class PageCahierJournal(
    val id: String,
    @SerialName("classe_id") val classeId: String,
    val jour: String,
    val visee: Boolean = false,
    val entrees: List<EntreeCahierJournal> = emptyList(),
)

@Serializable
data class EntreeCahierSaisie(
    @SerialName("demi_journee") val demiJournee: String,
    val domaine: String,
    val contenu: String,
)

@Serializable
data class EcrireCahierJournalBody(val entrees: List<EntreeCahierSaisie>)

/** Position d'un élève sur un domaine du livret. */
@Serializable
data class PositionLivret(val domaine: String, val maitrise: String)

/** Livret d'un élève pour une période (`GET /ecoles/livret/{annee}/{eleve}/{periode}`). */
@Serializable
data class LivretPeriode(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("annee_id") val anneeId: String,
    val periode: String,
    @SerialName("domaines_attendus") val domainesAttendus: List<String> = emptyList(),
    val positions: List<PositionLivret> = emptyList(),
    val appreciation: String? = null,
    val vise: Boolean = false,
)

@Serializable
data class PositionsLivretBody(val positions: List<PositionLivret>)

@Serializable
data class AppreciationLivretBody(val appreciation: String)

/** Membre de l'équipe d'une classe (le serveur ne rend que l'identifiant de la personne). */
@Serializable
data class MembreEquipeClasse(
    val id: String,
    @SerialName("user_id") val userId: String,
    /** `titulaire`, `remplacant`, `decloisonne`, `decharge` ou `atsem`. */
    val fonction: String,
    val du: String,
    val au: String? = null,
)

/** Une classe au tableau de l'école (`GET /ecoles/tableau`). */
@Serializable
data class ClasseTableau(
    @SerialName("classe_id") val classeId: String,
    val libelle: String,
    val effectif: Long = 0,
    val matin: String,
    @SerialName("apres_midi") val apresMidi: String,
)

/** Élève dont les absences sans motif légitime atteignent le seuil. */
@Serializable
data class AlerteEleveEcole(
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val prenom: String,
    val classe: String,
    @SerialName("demi_journees") val demiJournees: Long,
)

@Serializable
data class EcoleTableau(
    @SerialName("site_id") val siteId: String,
    val nom: String,
    val seuil: Int,
    @SerialName("sans_classe") val sansClasse: String? = null,
    val classes: List<ClasseTableau> = emptyList(),
    val alertes: List<AlerteEleveEcole> = emptyList(),
)

@Serializable
data class TableauEcoles(val jour: String, val ecoles: List<EcoleTableau> = emptyList())

/** Saisie en cours d'une ligne d'appel (avant envoi). `statut` nul : l'élève n'est pas encore pointé. */
data class SaisieAppel(val statut: String? = null, val heure: String = "", val motif: String = "inconnu")

/** Saisie en cours d'une entrée du cahier journal. */
data class EntreeEdition(val demiJournee: String = "matin", val domaine: String = "francais", val contenu: String = "")

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur valide, droits compris. */
object Ecole {
    val MODULE = Module("ECOLE", "École", 212, "mes_classes")

    /**
     * Proposé au personnel qui enseigne ou qui peut faire l'appel de tout l'établissement ; le serveur juge chaque appel
     * (une classe du second degré est refusée par l'ouverture de l'appel). Les directions d'école passent par ces droits.
     */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == PERSONNEL && (c.enseigne || c.a("appel.faire_tout") || c.a("cahier.viser"))
    }

    const val MESSAGE_COUPURE = "La connexion a échoué. Réessayez sans quitter l'écran : rien ne sera enregistré deux fois, et quitter l'écran effacerait la saisie non envoyée."

    // ---------- Classes ----------

    private val NIVEAUX = setOf("TPS", "PS", "MS", "GS", "CP", "CE1", "CE2", "CM1", "CM2")

    /** Le niveau (« CE1 », « CE1-CE2 », « CM2 ») est un niveau du premier degré ; inconnu : le serveur tranchera. */
    fun niveauPremierDegre(niveau: String?): Boolean? {
        if (niveau.isNullOrBlank()) return null
        val jetons = niveau.uppercase().split(Regex("[^A-Z0-9]+")).filter { it.isNotEmpty() }
        return jetons.any { it in NIVEAUX }
    }

    /** Classes du premier degré ; si aucune n'est reconnue, toutes (le serveur refuse ce qui n'est pas une école). */
    fun classesAffichees(classes: List<ClasseEcole>): List<ClasseEcole> {
        val ecoles = classes.filter { niveauPremierDegre(it.niveau) != false }
        return ecoles.ifEmpty { classes }
    }

    fun titreClasse(c: ClasseEcole): String = c.libelle.ifBlank { c.code }

    fun nomEleve(eleves: List<EleveClasseEcole>, id: String): String =
        eleves.firstOrNull { it.id == id }?.let { "${it.prenom} ${it.nom}".trim() } ?: "Élève"

    /**
     * Les élèves dans l'ordre alphabétique du nom. Avec `attendus`, la liste est celle de l'appel : un attendu dont le
     * nom manque garde sa ligne (« Élève »), pour ne jamais être pointé sans être vu.
     */
    fun elevesTries(eleves: List<EleveClasseEcole>, attendus: List<String>? = null): List<EleveClasseEcole> =
        (attendus?.map { id -> eleves.firstOrNull { it.id == id } ?: EleveClasseEcole(id, "", "Élève") } ?: eleves)
            .sortedWith(compareBy({ it.nom.lowercase() }, { it.prenom.lowercase() }))

    // ---------- Appel ----------

    val DEMI_JOURNEES = listOf("matin", "apres_midi")
    val MOTIFS = listOf("inconnu", "maladie", "rdv_medical", "famille", "transport", "intemperies", "autre")

    /** Motifs de réouverture d'un appel clôturé : la liste codée du serveur, distincte des motifs d'absence. */
    val MOTIFS_REOUVERTURE = listOf("erreur_saisie", "information_tardive", "demande_famille", "autre")

    fun libelleMotifReouverture(code: String) = when (code) {
        "erreur_saisie" -> "Erreur de saisie"
        "information_tardive" -> "Information arrivée après coup"
        "demande_famille" -> "Demande de la famille"
        else -> "Autre"
    }

    /** La correction d'un appel clôturé appartient à la direction et au secrétariat, pas au professeur (le serveur juge). */
    fun peutRouvrirAppel(role: String) = role != "prof"

    fun libelleDemiJournee(code: String) = when (code) {
        "matin" -> "Matin"
        "apres_midi" -> "Après-midi"
        else -> code
    }

    /** Matin avant 12 h, après-midi ensuite (comme le web). */
    fun demiJourneeParDefaut(heure: Int) = if (heure < 12) "matin" else "apres_midi"

    fun libelleMotif(code: String) = when (code) {
        "inconnu" -> "Motif non connu"
        "maladie" -> "Maladie"
        "rdv_medical" -> "Rendez-vous médical"
        "famille" -> "Raison familiale"
        "transport" -> "Transport"
        "intemperies" -> "Intempéries"
        "autre" -> "Autre"
        else -> code
    }

    fun libelleStatut(code: String?) = when (code) {
        "present" -> "Présent"
        "absent" -> "Absent"
        "retard" -> "En retard"
        else -> "À pointer"
    }

    /** Reprend les lignes déjà enregistrées de l'appel (reprise d'un appel commencé ou correction). */
    fun saisiesDepuis(appel: AppelEcole): Map<String, SaisieAppel> =
        appel.lignes.associate { l ->
            l.eleveId to SaisieAppel(l.statut, l.heureArrivee?.take(5) ?: "", l.motif.ifBlank { "inconnu" })
        }

    /** « Tous présents » : pointe présents les élèves attendus qui ne sont pas encore pointés (jamais les absents déjà notés). */
    fun toutPresent(attendus: List<String>, saisies: Map<String, SaisieAppel>): Map<String, SaisieAppel> {
        val out = saisies.toMutableMap()
        attendus.forEach { id -> if (out[id]?.statut == null) out[id] = SaisieAppel("present") }
        return out
    }

    fun sansStatut(attendus: List<String>, saisies: Map<String, SaisieAppel>): List<String> =
        attendus.filter { saisies[it]?.statut == null }

    fun erreurHeure(s: SaisieAppel): String? =
        if (s.statut == "retard" && Retards.heure(s.heure) == null) "Heure d'arrivée au format 08:20." else null

    /** Première erreur de saisie à corriger avant l'envoi (`null` : prêt). */
    fun erreurSaisie(saisies: Map<String, SaisieAppel>, eleves: List<EleveClasseEcole>): String? {
        for ((id, s) in saisies) {
            val e = erreurHeure(s)
            if (e != null) return "${nomEleve(eleves, id)} : $e"
        }
        return null
    }

    /** Lignes à envoyer : seulement les élèves pointés ; un présent n'a ni heure ni motif, un retard n'a pas de motif. */
    fun lignesAEnvoyer(saisies: Map<String, SaisieAppel>): List<LigneAppelEcoleSaisie> =
        saisies.mapNotNull { (id, s) ->
            when (s.statut) {
                "present" -> LigneAppelEcoleSaisie(id, "present")
                "absent" -> LigneAppelEcoleSaisie(id, "absent", motif = s.motif.ifBlank { "inconnu" })
                "retard" -> LigneAppelEcoleSaisie(id, "retard", heureArrivee = Retards.heure(s.heure))
                else -> null
            }
        }.sortedBy { it.eleveId }

    /** « 12 présents · 2 absents · 1 en retard · 3 à pointer ». */
    fun resume(attendus: List<String>, saisies: Map<String, SaisieAppel>): String {
        fun n(statut: String?) = attendus.count { saisies[it]?.statut == statut }
        val p = n("present")
        val a = n("absent")
        val r = n("retard")
        val reste = n(null)
        return listOf(
            "$p ${if (p > 1) "présents" else "présent"}",
            "$a ${if (a > 1) "absents" else "absent"}",
            "$r en retard",
            "$reste à pointer",
        ).joinToString(" · ")
    }

    fun confirmationCloture(attendus: List<String>, saisies: Map<String, SaisieAppel>, demi: String): String =
        "Clôturer l'appel du ${libelleDemiJournee(demi).lowercase()} ? ${resume(attendus, saisies)}. Une correction ensuite demandera un motif."

    fun motifReouvertureValide(motif: String) = motif in MOTIFS_REOUVERTURE

    // ---------- Cahier journal ----------

    val DOMAINES_CAHIER = listOf(
        "langage", "francais", "mathematiques", "langues_vivantes", "eps", "arts", "emc",
        "sciences", "histoire_geographie", "explorer_le_monde", "numerique", "vie_de_classe", "autre",
    )
    const val CAHIER_ENTREES_MAX = 40
    const val CAHIER_CONTENU_MAX = 2000

    fun libelleDomaine(code: String) = when (code) {
        "langage" -> "Langage"
        "francais" -> "Français"
        "mathematiques" -> "Mathématiques"
        "langues_vivantes" -> "Langues vivantes"
        "eps" -> "EPS"
        "arts" -> "Arts"
        "emc" -> "Enseignement moral et civique"
        "sciences" -> "Sciences"
        "histoire_geographie" -> "Histoire-géographie"
        "explorer_le_monde" -> "Explorer le monde"
        "numerique" -> "Numérique"
        "vie_de_classe" -> "Vie de classe"
        "autre" -> "Autre"
        else -> code
    }

    fun editionDepuis(page: PageCahierJournal?): List<EntreeEdition> =
        page?.entrees?.sortedBy { it.rang }?.map { EntreeEdition(it.demiJournee, it.domaine, it.contenu) } ?: emptyList()

    fun erreurCahier(entrees: List<EntreeEdition>): String? {
        if (entrees.size > CAHIER_ENTREES_MAX) return "Au plus $CAHIER_ENTREES_MAX entrées par page."
        entrees.forEachIndexed { i, e ->
            if (e.contenu.isBlank()) return "L'entrée ${i + 1} est vide : rédigez-la ou supprimez-la."
            if (e.contenu.trim().length > CAHIER_CONTENU_MAX) return "L'entrée ${i + 1} dépasse $CAHIER_CONTENU_MAX caractères."
        }
        return null
    }

    /** Matin d'abord, puis après-midi ; l'ordre de saisie est gardé dans chaque demi-journée. */
    fun entreesAEnvoyer(entrees: List<EntreeEdition>): List<EntreeCahierSaisie> =
        entrees.withIndex()
            .sortedWith(compareBy({ DEMI_JOURNEES.indexOf(it.value.demiJournee) }, { it.index }))
            .map { EntreeCahierSaisie(it.value.demiJournee, it.value.domaine, it.value.contenu.trim()) }

    fun resumeCahier(page: PageCahierJournal?): String = when {
        page == null -> "Aucune page pour ce jour."
        page.visee -> "Page visée par la direction : elle ne peut plus être modifiée."
        page.entrees.isEmpty() -> "Page vide."
        else -> "${page.entrees.size} ${if (page.entrees.size > 1) "entrées" else "entrée"} · à viser par la direction."
    }

    // ---------- Tableau de l'école ----------

    fun libelleEtatAppel(etat: String) = when (etat) {
        "fait" -> "fait"
        "en_cours" -> "en cours"
        "a_faire" -> "à faire"
        "en_retard" -> "en retard"
        "sans_classe" -> "pas de classe"
        else -> etat
    }

    fun nombreEnRetard(classes: List<ClasseTableau>): Int =
        classes.sumOf { c -> listOf(c.matin, c.apresMidi).count { it == "en_retard" } }

    fun resumeRetards(classes: List<ClasseTableau>): String = when (val n = nombreEnRetard(classes)) {
        0 -> "Aucun appel en retard."
        1 -> "1 appel en retard."
        else -> "$n appels en retard."
    }

    // ---------- Livret ----------

    val PERIODES = listOf("T1", "T2", "T3", "S1", "S2", "BF")
    val MAITRISES = listOf("non_atteints", "partiellement_atteints", "atteints", "depasses")
    const val APPRECIATION_MAX = 600

    fun libellePeriode(code: String) = when (code) {
        "T1" -> "Trimestre 1"
        "T2" -> "Trimestre 2"
        "T3" -> "Trimestre 3"
        "S1" -> "Semestre 1"
        "S2" -> "Semestre 2"
        "BF" -> "Bilan de fin de cycle"
        else -> code
    }

    fun libelleMaitrise(code: String?) = when (code) {
        "non_atteints" -> "Objectifs non atteints"
        "partiellement_atteints" -> "Objectifs partiellement atteints"
        "atteints" -> "Objectifs atteints"
        "depasses" -> "Objectifs dépassés"
        else -> "Pas encore positionné"
    }

    fun libelleDomaineLivret(code: String) = if (code == "langage") "Langage" else libelleDomaine(code)

    fun choixDepuis(livret: LivretPeriode): Map<String, String> = livret.positions.associate { it.domaine to it.maitrise }

    /** Positions à envoyer : les domaines attendus déjà choisis, dans l'ordre du serveur. */
    fun positionsAEnvoyer(attendus: List<String>, choix: Map<String, String>): List<PositionLivret> =
        attendus.mapNotNull { d -> choix[d]?.let { PositionLivret(d, it) } }

    fun erreurAppreciation(texte: String): String? =
        if (texte.trim().length > APPRECIATION_MAX) "L'appréciation dépasse $APPRECIATION_MAX caractères." else null

    /** Domaines du cycle 1 et des cycles 2-3, comme le serveur. */
    private val DOMAINES_PAR_CYCLE = listOf(
        setOf("langage", "eps", "arts", "mathematiques", "explorer_le_monde"),
        setOf("francais", "mathematiques", "langues_vivantes", "eps", "arts", "emc", "sciences", "histoire_geographie", "numerique"),
    )

    /**
     * Le visa exige une appréciation et tous les domaines d'un des cycles de la classe : une classe à deux cycles
     * (GS-CP) n'exige pas les deux. Le serveur reste juge.
     */
    fun pretAViser(livret: LivretPeriode, choix: Map<String, String>, appreciation: String): Boolean {
        val attendus = livret.domainesAttendus
        if (livret.vise || attendus.isEmpty() || appreciation.isBlank()) return false
        return attendus.all { choix[it] != null } ||
            DOMAINES_PAR_CYCLE.any { c -> attendus.containsAll(c) && c.all { choix[it] != null } }
    }

    /** Seules les positions qui diffèrent de ce qui a été lu : ne pas reprendre à son compte la saisie d'un autre. */
    fun choixModifies(livret: LivretPeriode, choix: Map<String, String>): Map<String, String> {
        val lus = choixDepuis(livret)
        return choix.filter { (d, m) -> lus[d] != m }
    }

    fun appreciationModifiee(livret: LivretPeriode, appreciation: String) =
        appreciation.trim() != livret.appreciation.orEmpty().trim()

    fun aDesChangements(livret: LivretPeriode, choix: Map<String, String>, appreciation: String) =
        choixModifies(livret, choix).isNotEmpty() || appreciationModifiee(livret, appreciation)

    /** Le visa ne porte que sur ce qui est enregistré : rien ne doit rester à envoyer. */
    fun visaPossible(livret: LivretPeriode, choix: Map<String, String>, appreciation: String) =
        !aDesChangements(livret, choix, appreciation) && pretAViser(livret, choix, appreciation)

    fun resumeLivret(livret: LivretPeriode, choix: Map<String, String>): String {
        val faits = livret.domainesAttendus.count { choix[it] != null }
        val total = livret.domainesAttendus.size
        return when {
            livret.vise -> "Livret visé par la direction."
            total == 0 -> "Aucun domaine à positionner pour cette classe."
            else -> "$faits domaine${if (faits > 1) "s" else ""} sur $total positionné${if (faits > 1) "s" else ""}."
        }
    }

    // ---------- Équipe ----------

    private val ORDRE_FONCTIONS = listOf("titulaire", "remplacant", "decloisonne", "decharge", "atsem")

    fun libelleFonction(code: String) = when (code) {
        "titulaire" -> "Enseignant titulaire"
        "remplacant" -> "Enseignant remplaçant"
        "decloisonne" -> "Enseignant en décloisonnement"
        "decharge" -> "Enseignant en décharge"
        "atsem" -> "ATSEM"
        else -> code
    }

    fun equipeTriee(equipe: List<MembreEquipeClasse>): List<MembreEquipeClasse> =
        equipe.sortedWith(compareBy({ ORDRE_FONCTIONS.indexOf(it.fonction).let { i -> if (i < 0) ORDRE_FONCTIONS.size else i } }, { it.du }))

    /** « depuis le 01/09/2026 » ou « du 01/09/2026 au 30/06/2027 » (dates en `AAAA-MM-JJ`, formatées par `dateFr`). */
    fun periodeEquipe(m: MembreEquipeClasse, dateFr: (String) -> String): String =
        if (m.au == null) "depuis le ${dateFr(m.du)}" else "du ${dateFr(m.du)} au ${dateFr(m.au)}"

    /** Le membre est en poste ce `jour` (comparaison de dates ISO, qui se trient comme du texte). */
    fun enPoste(m: MembreEquipeClasse, jour: String): Boolean = m.du <= jour && (m.au == null || jour <= m.au)

    fun libelleMembre(m: MembreEquipeClasse, moi: String?): String =
        if (m.userId == moi) "${libelleFonction(m.fonction)} (vous)" else libelleFonction(m.fonction)
}

// ---------- Appels ----------

suspend fun ApiClient.mesClassesEcole(jour: String): List<ClasseEcole> =
    get("/referentiel/mes-classes?jour=${ApiClient.q(jour)}&premier_degre=true", ListSerializer(ClasseEcole.serializer()))

suspend fun ApiClient.classeEcole(id: String, jour: String): ClasseDetailEcole =
    get("/referentiel/classes/${ApiClient.seg(id)}?jour=${ApiClient.q(jour)}", ClasseDetailEcole.serializer())

/** Ouvre (ou retrouve) l'appel de la classe ce jour-là : idempotent côté serveur. */
suspend fun ApiClient.ouvrirAppelEcole(classeId: String, jour: String, demiJournee: String, cle: String? = null): AppelEcole =
    post("/ecoles/appels", json.encodeToString(OuvrirAppelEcoleBody.serializer(), OuvrirAppelEcoleBody(classeId, jour, demiJournee)), AppelEcole.serializer(), cle = cle)

suspend fun ApiClient.saisirAppelEcole(appelId: String, lignes: List<LigneAppelEcoleSaisie>, cle: String? = null): AppelEcole =
    post(
        "/ecoles/appels/${ApiClient.seg(appelId)}/lignes",
        json.encodeToString(SaisirAppelEcoleBody.serializer(), SaisirAppelEcoleBody(lignes)),
        AppelEcole.serializer(),
        cle = cle,
    )

suspend fun ApiClient.cloturerAppelEcole(appelId: String, cle: String? = null): AppelEcole =
    post("/ecoles/appels/${ApiClient.seg(appelId)}/cloturer", "{}", AppelEcole.serializer(), cle = cle)

suspend fun ApiClient.rouvrirAppelEcole(appelId: String, motif: String, cle: String? = null): AppelEcole =
    post(
        "/ecoles/appels/${ApiClient.seg(appelId)}/rouvrir",
        json.encodeToString(RouvrirAppelEcoleBody.serializer(), RouvrirAppelEcoleBody(motif)),
        AppelEcole.serializer(),
        cle = cle,
    )

suspend fun ApiClient.cahierJournal(classeId: String, jour: String): PageCahierJournal? =
    get("/ecoles/classes/${ApiClient.seg(classeId)}/cahier-journal/${ApiClient.seg(jour)}", PageCahierJournal.serializer().nullable)

suspend fun ApiClient.ecrireCahierJournal(classeId: String, jour: String, entrees: List<EntreeCahierSaisie>, cle: String? = null): PageCahierJournal =
    put(
        "/ecoles/classes/${ApiClient.seg(classeId)}/cahier-journal/${ApiClient.seg(jour)}",
        json.encodeToString(EcrireCahierJournalBody.serializer(), EcrireCahierJournalBody(entrees)),
        PageCahierJournal.serializer(),
        cle = cle,
    )

suspend fun ApiClient.viserCahierJournal(pageId: String, cle: String? = null): PageCahierJournal =
    post("/ecoles/cahier-journal/${ApiClient.seg(pageId)}/viser", "{}", PageCahierJournal.serializer(), cle = cle)

suspend fun ApiClient.rouvrirCahierJournal(pageId: String, cle: String? = null): PageCahierJournal =
    post("/ecoles/cahier-journal/${ApiClient.seg(pageId)}/rouvrir", "{}", PageCahierJournal.serializer(), cle = cle)

private fun livretChemin(annee: String, eleve: String, periode: String) =
    "/ecoles/livret/${ApiClient.seg(annee)}/${ApiClient.seg(eleve)}/${ApiClient.seg(periode)}"

suspend fun ApiClient.livretEcole(annee: String, eleve: String, periode: String): LivretPeriode =
    get(livretChemin(annee, eleve, periode), LivretPeriode.serializer())

suspend fun ApiClient.positionnerLivretEcole(annee: String, eleve: String, periode: String, positions: List<PositionLivret>, cle: String? = null): LivretPeriode =
    put(
        livretChemin(annee, eleve, periode) + "/positions",
        json.encodeToString(PositionsLivretBody.serializer(), PositionsLivretBody(positions)),
        LivretPeriode.serializer(),
        cle = cle,
    )

suspend fun ApiClient.apprecierLivretEcole(annee: String, eleve: String, periode: String, appreciation: String, cle: String? = null): LivretPeriode =
    put(
        livretChemin(annee, eleve, periode) + "/appreciation",
        json.encodeToString(AppreciationLivretBody.serializer(), AppreciationLivretBody(appreciation)),
        LivretPeriode.serializer(),
        cle = cle,
    )

suspend fun ApiClient.viserLivretEcole(annee: String, eleve: String, periode: String, cle: String? = null): LivretPeriode =
    post(livretChemin(annee, eleve, periode) + "/viser", "{}", LivretPeriode.serializer(), cle = cle)

suspend fun ApiClient.equipeClasseEcole(classeId: String): List<MembreEquipeClasse> =
    get("/ecoles/classes/${ApiClient.seg(classeId)}/equipe", ListSerializer(MembreEquipeClasse.serializer()))

suspend fun ApiClient.tableauEcoles(jour: String): TableauEcoles =
    get("/ecoles/tableau?jour=${ApiClient.q(jour)}", TableauEcoles.serializer())

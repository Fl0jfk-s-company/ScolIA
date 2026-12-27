package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Discipline (socle 13, lot D11) : exclusion de cours, punition, incident depuis la ligne d'appel ----------
// Sources : `ent-api/src/discipline_d2.rs` (`exclure_du_cours`, `donner`, `types_punition`), `ent-api/src/discipline.rs` (`declarer`),
// `ent-types/src/discipline_d1.rs` et `discipline_d2.rs`. Le serveur décide de tout : droit sur l'élève (ses cours pour un
// professeur), exclusion une seule fois par appel et par élève, punitions interdites (R-DS2), contrôle du contenu du motif écrit
// pour la famille (aucun autre élève, aucune information de santé, aucune insulte). Écritures après confirmation, clé
// d'intention ; aucun brouillon conservé hors ligne. La famille voit le motif écrit pour elle, jamais le texte interne.

@Serializable
data class TypePunition(
    val id: String,
    val nature: String,
    val libelle: String,
    @SerialName("duree_defaut_minutes") val dureeDefautMinutes: Int? = null,
    val actif: Boolean = true,
    val ordre: Int = 0,
)

@Serializable
data class ExclusionCoursBody(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("motif_famille") val motifFamille: String,
    val travail: String,
    @SerialName("accompagne_par") val accompagnePar: String,
)

@Serializable
data class EleveMotifPunition(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("motif_famille") val motifFamille: String,
)

@Serializable
data class DonnerPunitionBody(
    @SerialName("type_id") val typeId: String,
    val eleves: List<EleveMotifPunition>,
    val travail: String? = null,
    @SerialName("duree_minutes") val dureeMinutes: Int? = null,
)

@Serializable
data class PunitionDonnee(
    val id: String,
    val numero: String,
    @SerialName("eleve_id") val eleveId: String,
    val etat: String,
)

@Serializable
data class PersonneIncident(@SerialName("eleve_id") val eleveId: String, val role: String)

@Serializable
data class DeclarerIncidentBody(
    @SerialName("survenu_le") val survenuLe: String,
    val precision: String,
    @SerialName("lieu_type") val lieuType: String,
    @SerialName("faits_internes") val faitsInternes: String,
    val gravite: String,
    val categories: List<String> = emptyList(),
    val personnes: List<PersonneIncident>,
)

@Serializable
data class IncidentDeclare(
    val id: String,
    val numero: String,
    val etat: String,
    val gravite: String,
    @SerialName("engagement_obligatoire") val engagementObligatoire: Boolean = false,
)

object SanctionsAppel {
    const val MAX_MOTIF = 500
    const val MAX_TRAVAIL = 1000
    const val MAX_FAITS = 8000

    val ACCOMPAGNEMENTS = listOf("seul", "delegue", "adulte")
    val GRAVITES = listOf("ordinaire", "importante", "immediate")
    val ROLES = listOf("auteur_presume", "victime", "temoin", "implique")

    fun libelleAccompagnement(a: String) = ExclusionsCours.libelleAccompagnement(a)
    fun libelleGravite(g: String) = FileDiscipline.libelleGravite(g)

    fun libelleRole(r: String) = when (r) {
        "auteur_presume" -> "Auteur présumé"
        "victime" -> "Victime"
        "temoin" -> "Témoin"
        "implique" -> "Impliqué"
        else -> r
    }

    const val AVERTISSEMENT_MOTIF = "Ce texte sera lu par la famille : ne citez aucun autre élève, aucune information de santé, aucune insulte (le serveur refuse sinon)."
    const val AVERTISSEMENT_INCIDENT = "Les faits restent internes : la famille ne les voit pas tels quels. Aucune alerte n'est envoyée : prévenez la direction vous-même si la gravité est immédiate."
    const val MESSAGE_COUPURE = "La connexion a échoué : l'enregistrement n'est peut-être pas fait. Ne le renvoyez pas tout de suite : vérifiez d'abord dans la file ou sur la fiche de l'élève."

    private fun ok(t: String, max: Int) = t.isNotBlank() && t.trim().length <= max

    /** Natures dont le travail à faire est obligatoire (règle du serveur) : l'exclusion de cours se donne depuis l'appel, pas ici. */
    fun travailObligatoire(t: TypePunition?) = t != null && t.nature in setOf("autre", "devoir_supplementaire", "travail_reparation")

    /** Types actifs par ordre : le serveur n'admet que ceux du règlement intérieur. */
    fun types(l: List<TypePunition>) = l.filter { it.actif && it.nature != "exclusion_cours" }.sortedWith(compareBy({ it.ordre }, { it.libelle }))

    fun exclusion(eleveId: String, motif: String, travail: String, accompagnePar: String): ExclusionCoursBody? =
        if (ok(motif, MAX_MOTIF) && ok(travail, MAX_TRAVAIL) && accompagnePar in ACCOMPAGNEMENTS) {
            ExclusionCoursBody(eleveId, motif.trim(), travail.trim(), accompagnePar)
        } else {
            null
        }

    fun punition(typeId: String?, eleveId: String, motif: String, travail: String, dureeMinutes: Int?, travailObligatoire: Boolean = false): DonnerPunitionBody? =
        if (typeId != null && (!travailObligatoire || travail.isNotBlank()) && ok(motif, MAX_MOTIF) && (travail.isBlank() || travail.trim().length <= MAX_TRAVAIL) && (dureeMinutes == null || dureeMinutes in 1..480)) {
            DonnerPunitionBody(typeId, listOf(EleveMotifPunition(eleveId, motif.trim())), travail.trim().ifEmpty { null }, dureeMinutes)
        } else {
            null
        }

    /** Fait « à l'instant », à la minute, dans la salle de cours (la ligne d'appel). */
    fun incident(eleveId: String, role: String, gravite: String, faits: String, maintenant: java.time.Instant = java.time.Instant.now()): DeclarerIncidentBody? =
        if (role in ROLES && gravite in GRAVITES && ok(faits, MAX_FAITS)) {
            DeclarerIncidentBody(
                survenuLe = maintenant.truncatedTo(java.time.temporal.ChronoUnit.SECONDS).toString(),
                precision = "minute",
                lieuType = "salle",
                faitsInternes = faits.trim(),
                gravite = gravite,
                personnes = listOf(PersonneIncident(eleveId, role)),
            )
        } else {
            null
        }

    fun questionExclusion(nom: String) = "Exclure $nom de votre cours ? Il sera attendu à la vie scolaire. Aucun message n'est envoyé à la famille."
    fun questionPunition(nom: String, libelle: String) = "Donner la punition « $libelle » à $nom ? Elle apparaîtra dans l'espace de la famille ; aucun message n'est envoyé."
    fun questionIncident(nom: String) = "Déclarer un incident concernant $nom ?"

    fun infoExclusion(nom: String, p: PunitionDonnee) = "$nom est exclu du cours (${p.numero}). La vie scolaire attend son arrivée."
    fun infoPunition(nom: String, p: PunitionDonnee) = "Punition ${p.numero} donnée à $nom."
    fun infoIncident(i: IncidentDeclare) = "Incident ${i.numero} déclaré" + (if (i.gravite == "immediate") " : aucune alerte n'est envoyée, prévenez la direction vous-même." else ".")

    fun intentionExclusion(appelId: String, b: ExclusionCoursBody) = "exclusion:$appelId:${b.eleveId}"
    fun intentionPunition(b: DonnerPunitionBody) = "punition:${b.typeId}:${b.eleves.joinToString(",") { it.eleveId }}:${b.eleves.joinToString { it.motifFamille }.hashCode()}"
    fun intentionIncident(b: DeclarerIncidentBody) = "incident:${b.personnes.joinToString(",") { it.eleveId }}:${b.gravite}:${b.survenuLe}:${b.faitsInternes.hashCode()}"
}

suspend fun ApiClient.typesPunition(): List<TypePunition> =
    get("/discipline/punitions/types", ListSerializer(TypePunition.serializer()))

suspend fun ApiClient.exclureDuCours(appelId: String, corps: ExclusionCoursBody, cle: String? = null): PunitionDonnee =
    post("/appels/${ApiClient.seg(appelId)}/discipline/exclusion", json.encodeToString(ExclusionCoursBody.serializer(), corps), PunitionDonnee.serializer(), cle = cle)

suspend fun ApiClient.donnerPunition(corps: DonnerPunitionBody, cle: String? = null): List<PunitionDonnee> =
    post("/discipline/punitions", json.encodeToString(DonnerPunitionBody.serializer(), corps), ListSerializer(PunitionDonnee.serializer()), cle = cle)

suspend fun ApiClient.declarerIncident(corps: DeclarerIncidentBody, cle: String? = null): IncidentDeclare =
    post("/discipline/incidents", json.encodeToString(DeclarerIncidentBody.serializer(), corps), IncidentDeclare.serializer(), cle = cle)

/** Repli quand l'exclusion n'a pas pu être transmise : l'élève ne doit pas circuler sans que la vie scolaire le sache. */
object ExclusionRepli {
    const val CONSIGNE = "L'exclusion n'est peut-être PAS transmise à la vie scolaire. Gardez l'élève en classe, ou faites-le accompagner et prévenez la vie scolaire de vive voix ou par téléphone. Réessayez dès que le réseau revient."
    const val PREVENUE = "J'ai prévenu la vie scolaire"

    fun banniere(nom: String) = "Exclusion de $nom non transmise : prévenez la vie scolaire, puis réessayez."

    /** Échec sans réponse fiable du serveur ; un refus motivé s'affiche tel quel. */
    fun nonTransmise(e: Throwable) = e is ErreurApi.HorsLigne || e is ErreurApi.Serveur
}

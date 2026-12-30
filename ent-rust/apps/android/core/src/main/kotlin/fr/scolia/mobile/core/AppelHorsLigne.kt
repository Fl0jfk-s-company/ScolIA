package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json

// ---------- Appel hors ligne (socle 12, lot AS10) : journal local d'opérations et envoi par lot ----------
// Sources : `ent-db/src/assiduite_as10.rs`, route `POST /assiduite/appels/{id}/lot-hors-ligne`. Chaque geste est une opération
// (`operation_id` UUID généré ici, élève, état, heure de l'appareil, version de base de la ligne) gardée dans un journal local ;
// au retour du réseau, un lot part en une fois. Le serveur applique chaque opération une seule fois (rejeu sans effet), relit
// les droits, refuse un appel de plus d'un jour et ne réécrit jamais une ligne changée entre-temps : il rend `appliquee`,
// `compatible`, `conflit` (la vie scolaire tranche) ou `refusee`. Les conflits se tranchent sur le web (D-003).

@Serializable
data class OperationAppel(
    @SerialName("operation_id") val operationId: String,
    @SerialName("eleve_id") val eleveId: String,
    val etat: String,
    val minutes: Int? = null,
    @SerialName("lieu_code") val lieuCode: String? = null,
    @SerialName("saisie_appareil_le") val saisieAppareilLe: String,
    @SerialName("version_base") val versionBase: Int? = null,
)

@Serializable
data class ValiderLotBody(@SerialName("confirme_non_pointes") val confirmeNonPointes: Boolean = false)

@Serializable
data class LotAppelBody(val operations: List<OperationAppel>, val valider: ValiderLotBody? = null)

@Serializable
data class ResultatOperationAppel(
    @SerialName("operation_id") val operationId: String,
    val resultat: String,
    @SerialName("raison_code") val raisonCode: String? = null,
    val rejouee: Boolean = false,
)

@Serializable
data class ReponseLotAppel(val resultats: List<ResultatOperationAppel> = emptyList(), val valide: Boolean = false)

/** Une séance du jour gardée sur le téléphone, avec les noms seuls, pour ouvrir l'appel sans réseau. */
@Serializable
data class ElevePrepare(@SerialName("eleve_id") val eleveId: String, @SerialName("eleve_label") val eleveLabel: String)

@Serializable
data class AppelPrepare(
    @SerialName("creneau_id") val creneauId: String,
    val jour: String,
    @SerialName("heure_debut") val heureDebut: String,
    @SerialName("heure_fin") val heureFin: String,
    val classe: String,
    @SerialName("matiere_libelle") val matiereLibelle: String,
    val salle: String? = null,
    val eleves: List<ElevePrepare> = emptyList(),
)

/** Bilan d'un envoi, dit à l'écran : ce qui est parti, ce qui demande la vie scolaire, ce qui est refusé. */
data class BilanLot(val envoyees: Int, val conflits: Int, val refusees: Int, val valide: Boolean)

/**
 * Journal local des opérations d'appel non envoyées. Logique pure (testée hors Android) ; la persistance chiffrée est celle de
 * l'application (`exporter` / `importer`), effacée à minuit et à la révocation de la session (R-AS32).
 */
class JournalAppelHorsLigne(
    private val identifiant: () -> String = { java.util.UUID.randomUUID().toString() },
    private val maintenant: () -> String = { java.time.Instant.now().toString() },
) {
    private val ops = LinkedHashMap<String, MutableList<OperationAppel>>()

    /** Appels dont la validation a été demandée sans réseau (identifiant → « non pointés confirmés »). */
    private val aValider = LinkedHashMap<String, Boolean>()

    /** Note un geste : « enregistré sur le téléphone, non envoyé ». Un geste identique au précédent du même élève n'est pas doublé. */
    fun noter(appelId: String, eleveId: String, etat: String, versionBase: Int?, minutes: Int? = null, lieuCode: String? = null): OperationAppel {
        val liste = ops.getOrPut(appelId) { mutableListOf() }
        val derniere = liste.lastOrNull { it.eleveId == eleveId }
        if (derniere != null && derniere.etat == etat && derniere.minutes == minutes && derniere.lieuCode == lieuCode) return derniere
        val o = OperationAppel(identifiant(), eleveId, etat, minutes, lieuCode, maintenant(), versionBase)
        liste += o
        return o
    }

    fun enAttente(appelId: String): List<OperationAppel> = ops[appelId].orEmpty().toList()

    /** Gestes et validations non envoyés. */
    fun nbEnAttente(): Int = ops.values.sumOf { it.size } + aValider.size

    fun appelsEnAttente(): List<String> = (ops.filterValues { it.isNotEmpty() }.keys + aValider.keys).distinct()

    fun demanderValidation(appelId: String, confirmeNonPointes: Boolean = false) {
        aValider[appelId] = confirmeNonPointes
    }

    fun validationDemandee(appelId: String): Boolean = appelId in aValider

    /** L'appel préparé hors ligne vient d'être ouvert au serveur : ses gestes passent sous son identifiant. */
    fun renommer(ancien: String, nouveau: String) {
        ops.remove(ancien)?.let { ops.getOrPut(nouveau) { mutableListOf() }.addAll(it) }
        aValider.remove(ancien)?.let { aValider[nouveau] = it }
    }

    /** Corps du lot à envoyer ; `null` s'il n'y a rien. L'ordre est celui de la saisie. */
    fun corps(appelId: String, valider: Boolean = false, confirmeNonPointes: Boolean = false): LotAppelBody? {
        val l = enAttente(appelId)
        val demande = aValider[appelId]
        if (l.isEmpty() && !valider && demande == null) return null
        val validation = if (valider || demande != null) ValiderLotBody(confirmeNonPointes || demande == true) else null
        return LotAppelBody(l, validation)
    }

    /** Retire du journal les opérations dont le serveur a rendu un résultat (tous les résultats sont définitifs). */
    fun appliquerReponse(appelId: String, r: ReponseLotAppel): BilanLot {
        val recus = r.resultats.map { it.operationId }.toSet()
        ops[appelId]?.removeAll { it.operationId in recus }
        if (ops[appelId]?.isEmpty() == true) ops.remove(appelId)
        // Le serveur a traité la demande de validation avec le lot (accordée ou non) : elle ne se rejoue pas seule.
        aValider.remove(appelId)
        return BilanLot(
            envoyees = r.resultats.size,
            conflits = r.resultats.count { it.resultat == "conflit" },
            refusees = r.resultats.count { it.resultat == "refusee" },
            valide = r.valide,
        )
    }

    /** Effacement (minuit, révocation de la session). */
    fun toutEffacer() {
        ops.clear()
        aValider.clear()
    }

    fun exporter(): String = json.encodeToString(JournalExporte.serializer(), JournalExporte(ops.mapValues { it.value.toList() }, aValider.toMap()))

    fun importer(texte: String) {
        toutEffacer()
        val e = json.decodeFromString(JournalExporte.serializer(), texte)
        e.operations.forEach { (k, v) -> if (v.isNotEmpty()) ops[k] = v.toMutableList() }
        aValider.putAll(e.aValider)
    }

    @Serializable
    private data class JournalExporte(val operations: Map<String, List<OperationAppel>>, val aValider: Map<String, Boolean> = emptyMap())

    private companion object {
        val json = Json { ignoreUnknownKeys = true }
    }
}

object AppelHorsLigne {
    const val CHEMIN_PREPARATION = "/appels/preparation"
    val listePreparee = ListSerializer(AppelPrepare.serializer())

    const val MESSAGE_VALIDATION_DIFFEREE = "Sans réseau : la validation est gardée sur le téléphone et partira avec vos gestes."

    fun idLocal(creneauId: String, jour: String) = "local:$creneauId:$jour"

    fun estLocal(appelId: String) = appelId.startsWith("local:")

    /** Feuille d'appel reconstruite sans réseau : tout le monde présent, sauf les gestes déjà gardés sur le téléphone. */
    fun appelLocal(p: AppelPrepare, journal: JournalAppelHorsLigne): Appel {
        val id = idLocal(p.creneauId, p.jour)
        val dernier = journal.enAttente(id).associate { it.eleveId to it.etat }
        return Appel(
            id = id, classe = p.classe, jour = p.jour, statut = "ouvert", creneauId = p.creneauId, matiereLibelle = p.matiereLibelle,
            lignes = p.eleves.map { AppelLigne(it.eleveId, it.eleveLabel, dernier[it.eleveId] ?: EtatAppel.PRESENT.code) },
        )
    }

    const val MESSAGE_COUPURE = "Le réseau a coupé pendant l'envoi : vos gestes restent sur le téléphone et repartiront sans être comptés deux fois."

    fun libelleBilan(b: BilanLot): String {
        val base = if (b.envoyees == 1) "1 geste envoyé" else "${b.envoyees} gestes envoyés"
        val suite = buildList {
            if (b.valide) add("appel validé")
            if (b.conflits > 0) add("${b.conflits} à trancher par la vie scolaire")
            if (b.refusees > 0) add("${b.refusees} refusé${if (b.refusees > 1) "s" else ""}")
        }
        return if (suite.isEmpty()) base + "." else base + " : " + suite.joinToString(", ") + "."
    }

    fun libelleEnAttente(n: Int) = when (n) {
        0 -> "Rien en attente."
        1 -> "1 geste enregistré sur le téléphone, non envoyé."
        else -> "$n gestes enregistrés sur le téléphone, non envoyés."
    }
}

suspend fun ApiClient.envoyerLotAppel(appelId: String, corps: LotAppelBody): ReponseLotAppel =
    post("/assiduite/appels/${ApiClient.seg(appelId)}/lot-hors-ligne", json.encodeToString(LotAppelBody.serializer(), corps), ReponseLotAppel.serializer())

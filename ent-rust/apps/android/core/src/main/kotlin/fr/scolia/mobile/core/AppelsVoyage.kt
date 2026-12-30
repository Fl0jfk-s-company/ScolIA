package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.MapSerializer
import kotlinx.serialization.json.Json
import kotlinx.serialization.serializer

// ---------- Voyages : fiche d'appel et appels d'étape hors ligne (socle 42, VOY-203, CV-39, CV-41) ----------
// Sources : `ent-db/src/voyages_appels_repo.rs` (`GET /voyages/{id}/appel/fiche`, porteur et encadrants de la sortie seulement) et
// `voyages_appel_etape.rs` (`POST /voyages/{id}/appels-etape`, lot de 50 au plus). L'encadrant garde la fiche chiffrée sur le
// téléphone (jusqu'à la fin de la sortie, 14 jours au plus), prend l'appel sans réseau, puis le lot part au retour du réseau :
// chaque appel porte sa clé d'appareil (`cle_client`) et l'heure du geste (`fait_le`) ; un renvoi ne double rien. Le serveur juge
// chaque appel seul. La fiche ne contient aucune donnée de santé. Effacée à la fin de la session (perte du téléphone : au
// prochain contact, CV-40).

@Serializable
data class EtapeFiche(
    val id: String,
    val ordre: Int = 0,
    val type: String = "",
    val debut: String = "",
    val fin: String? = null,
    val lieu: String? = null,
    @SerialName("appel_requis") val appelRequis: Boolean = false,
)

@Serializable
data class ContactFiche(
    val nom: String,
    val prenom: String? = null,
    val relation: String = "",
    val telephone: String? = null,
    @SerialName("telephone_2") val telephone2: String? = null,
)

@Serializable
data class ParticipantFiche(
    @SerialName("participant_id") val participantId: String,
    val nom: String,
    val prenom: String,
    val contacts: List<ContactFiche> = emptyList(),
)

@Serializable
data class AdulteFiche(val nom: String, val prenom: String? = null, val role: String = "", val telephone: String? = null)

@Serializable
data class FicheAppelVoyage(
    @SerialName("sortie_id") val sortieId: String,
    val titre: String,
    val etat: String = "",
    val debut: String = "",
    val fin: String = "",
    @SerialName("point_rendez_vous") val pointRendezVous: String? = null,
    @SerialName("consignes_transport") val consignesTransport: String? = null,
    val etapes: List<EtapeFiche> = emptyList(),
    val participants: List<ParticipantFiche> = emptyList(),
    val adultes: List<AdulteFiche> = emptyList(),
    @SerialName("generee_le") val genereeLe: String = "",
)

@Serializable
data class AppelEtapeSaisie(
    @SerialName("cle_client") val cleClient: String,
    @SerialName("etape_id") val etapeId: String,
    @SerialName("fait_le") val faitLe: String,
    val presents: List<String>,
)

@Serializable
data class ResultatAppelEtape(
    @SerialName("cle_client") val cleClient: String,
    val accepte: Boolean = false,
    val deja: Boolean = false,
    val erreur: String? = null,
    val attendus: Int = 0,
    val presents: Int = 0,
    val absents: Int = 0,
    @SerialName("absents_ids") val absentsIds: List<String> = emptyList(),
    val differe: Boolean = false,
)

@Serializable
data class IndexFiche(val id: String, val titre: String)

/** Bilan d'un envoi, dit à l'écran. `absentsIds` : à retrouver tout de suite (CV-39). */
data class BilanAppelsEtape(
    val envoyes: Int,
    val differes: Int,
    val refuses: List<String>,
    val absentsIds: List<String>,
) {
    operator fun plus(o: BilanAppelsEtape) =
        BilanAppelsEtape(envoyes + o.envoyes, differes + o.differes, refuses + o.refuses, (absentsIds + o.absentsIds).distinct())
}

/** Un appel gardé sur le téléphone. `refus` : le serveur l'a refusé ; il reste là jusqu'à être refait ou abandonné. */
@Serializable
data class AppelGarde(val saisie: AppelEtapeSaisie, val refus: String? = null)

/**
 * Journal local des appels d'étape non envoyés ou refusés. Logique pure (testée hors Android) ; la persistance chiffrée est celle
 * de l'application (`exporter` / `importer`), effacée à la fin de la session.
 */
class JournalAppelsVoyage(
    private val identifiant: () -> String = { java.util.UUID.randomUUID().toString() },
    private val maintenant: () -> String = { java.time.Instant.now().toString() },
) {
    private val appels = LinkedHashMap<String, MutableList<AppelGarde>>()

    /** Note un appel : « enregistré sur le téléphone, non envoyé ». Les présents sont dédoublonnés. */
    fun noter(sortieId: String, etapeId: String, presents: Collection<String>): AppelEtapeSaisie {
        val a = AppelEtapeSaisie(identifiant(), etapeId, maintenant(), presents.distinct())
        appels.getOrPut(sortieId) { mutableListOf() } += AppelGarde(a)
        return a
    }

    /** Appels à envoyer (les refusés n'y sont pas). */
    fun enAttente(sortieId: String): List<AppelEtapeSaisie> = appels[sortieId].orEmpty().filter { it.refus == null }.map { it.saisie }

    fun refuses(sortieId: String): List<AppelGarde> = appels[sortieId].orEmpty().filter { it.refus != null }

    fun nbEnAttente(): Int = appels.keys.sumOf { enAttente(it).size }

    /** Sorties qui ont quelque chose à envoyer ou à reprendre, même terminées. */
    fun sorties(): List<String> = appels.keys.toList()

    fun estVide(): Boolean = appels.isEmpty()

    /** Prochain lot à envoyer (50 au plus, dans l'ordre de saisie) ; `null` s'il n'y a rien. */
    fun lot(sortieId: String): List<AppelEtapeSaisie>? = enAttente(sortieId).take(AppelsVoyage.LOT_MAX).takeIf { it.isNotEmpty() }

    /** Les appels acceptés quittent le téléphone ; les refusés y restent, avec la raison. */
    fun appliquerReponse(sortieId: String, resultats: List<ResultatAppelEtape>): BilanAppelsEtape {
        val recus = resultats.associateBy { it.cleClient }
        val liste = appels[sortieId]
        if (liste != null) {
            val restants = liste.mapNotNull { g ->
                val r = recus[g.saisie.cleClient]
                when {
                    r == null -> g
                    r.accepte -> null
                    else -> g.copy(refus = AppelsVoyage.libelleErreur(r.erreur))
                }
            }
            if (restants.isEmpty()) appels.remove(sortieId) else appels[sortieId] = restants.toMutableList()
        }
        val acceptes = resultats.filter { it.accepte }
        return BilanAppelsEtape(
            envoyes = acceptes.size,
            differes = acceptes.count { it.differe },
            refuses = resultats.filter { !it.accepte }.map { AppelsVoyage.libelleErreur(it.erreur) },
            absentsIds = acceptes.flatMap { it.absentsIds }.distinct(),
        )
    }

    /** Refait un appel refusé avec la liste à jour : les présents qui ne sont plus attendus en sortent ; l'heure du geste reste. */
    fun refaire(sortieId: String, cleClient: String, attendus: Collection<String>) {
        val liste = appels[sortieId] ?: return
        val i = liste.indexOfFirst { it.saisie.cleClient == cleClient && it.refus != null }
        if (i < 0) return
        val s = liste[i].saisie
        liste[i] = AppelGarde(s.copy(presents = s.presents.filter { it in attendus.toSet() }))
    }

    fun abandonner(sortieId: String, cleClient: String) {
        appels[sortieId]?.removeAll { it.saisie.cleClient == cleClient }
        if (appels[sortieId]?.isEmpty() == true) appels.remove(sortieId)
    }

    fun toutEffacer() = appels.clear()

    fun exporter(): String = json.encodeToString(Carte, appels.mapValues { it.value.toList() })

    fun importer(texte: String) {
        appels.clear()
        json.decodeFromString(Carte, texte).forEach { (k, v) -> if (v.isNotEmpty()) appels[k] = v.toMutableList() }
    }

    private companion object {
        val json = Json { ignoreUnknownKeys = true }
        val Carte = MapSerializer(serializer<String>(), ListSerializer(AppelGarde.serializer()))
    }
}

/** Ce qu'un envoi de tout le journal a donné. `erreur` : la première erreur du serveur ; ce qui n'est pas parti reste gardé. */
data class EnvoiAppels(
    val bilans: Map<String, BilanAppelsEtape> = emptyMap(),
    val coupure: Boolean = false,
    val erreur: ErreurApi? = null,
)

/**
 * Envoie les appels en attente de toutes les sorties (même terminées). Rien ne se perd sur erreur : une coupure ou une session
 * finie arrête tout ; toute autre erreur laisse cette sortie de côté et passe à la suivante.
 */
suspend fun JournalAppelsVoyage.envoyerEnAttente(
    envoyer: suspend (sortieId: String, lot: List<AppelEtapeSaisie>) -> List<ResultatAppelEtape>,
    persister: () -> Unit = {},
): EnvoiAppels {
    val bilans = LinkedHashMap<String, BilanAppelsEtape>()
    var erreur: ErreurApi? = null
    for (sortieId in sorties()) {
        while (true) {
            val lot = lot(sortieId) ?: break
            try {
                val r = envoyer(sortieId, lot)
                val b = appliquerReponse(sortieId, r)
                persister()
                bilans[sortieId] = bilans[sortieId]?.plus(b) ?: b
                // Aucun résultat pour ce lot : on n'insiste pas (pas de boucle).
                if (r.none { x -> lot.any { it.cleClient == x.cleClient } }) break
            } catch (e: ErreurApi.HorsLigne) {
                return EnvoiAppels(bilans, coupure = true, erreur = erreur)
            } catch (e: ErreurApi.NonAuthentifie) {
                return EnvoiAppels(bilans, erreur = e)
            } catch (e: ErreurApi.AppliTropAncienne) {
                return EnvoiAppels(bilans, erreur = e)
            } catch (e: ErreurApi) {
                if (erreur == null) erreur = e
                break
            }
        }
    }
    return EnvoiAppels(bilans, erreur = erreur)
}

object AppelsVoyage {
    const val LOT_MAX = 50
    private const val JOUR_MS = 24L * 60 * 60 * 1000

    const val MESSAGE_COUPURE = "Pas de réseau : l'appel reste sur le téléphone et repartira à la prochaine ouverture de l'appli avec le réseau, sans être compté deux fois."

    fun cleFiche(sortieId: String) = "voyage.fiche_appel.$sortieId"

    /** Clé de stockage du journal des appels non envoyés. */
    const val CLE_JOURNAL = "voyage.appels_etape.journal"

    /** Index des fiches gardées sur le téléphone (identifiant, titre). */
    const val CLE_INDEX = "voyage.fiche_appel.index"

    fun encoderIndex(l: List<Pair<String, String>>): String =
        Json.encodeToString(ListSerializer(IndexFiche.serializer()), l.map { IndexFiche(it.first, it.second) })

    fun decoderIndex(texte: String): List<Pair<String, String>> =
        try {
            Json.decodeFromString(ListSerializer(IndexFiche.serializer()), texte).map { it.id to it.titre }
        } catch (e: Exception) {
            emptyList()
        }

    /** Sorties où l'on peut préparer et faire l'appel : prête ou en cours, et détail permis (porteur ou encadrant). */
    fun appelPossible(v: VoyageResume): Boolean = v.accesDetail && v.etat in setOf("prete", "en_cours")

    /** La fiche reste jusqu'au lendemain de la fin de la sortie, 14 jours au plus (`EntreeCache` borne déjà à 14 jours). */
    fun entreeFiche(f: FicheAppelVoyage, texteJson: String, maintenantMs: Long): EntreeCache {
        val fin = try { java.time.Instant.parse(f.fin).toEpochMilli() } catch (e: Exception) { maintenantMs }
        return EntreeCache(texteJson, maintenantMs, maxOf(fin, maintenantMs) + JOUR_MS, DureeCache.PLAFOND_VOYAGE_MS)
    }

    /** Participants attendus, dans l'ordre de la fiche. */
    fun attendus(f: FicheAppelVoyage): List<String> = f.participants.map { it.participantId }

    /** Étapes à appeler d'abord, puis les autres. */
    fun etapesTriees(f: FicheAppelVoyage): List<EtapeFiche> =
        f.etapes.sortedWith(compareByDescending<EtapeFiche> { it.appelRequis }.thenBy { it.ordre })

    /** Les absents, à retrouver tout de suite : noms pris sur la fiche (téléphone), jamais renvoyés par le serveur. */
    fun absents(f: FicheAppelVoyage, presents: Collection<String>): List<ParticipantFiche> =
        f.participants.filter { it.participantId !in presents.toSet() }

    fun libelleBilan(b: BilanAppelsEtape): String {
        val base = when (b.envoyes) {
            0 -> "Aucun appel envoyé"
            1 -> "1 appel envoyé"
            else -> "${b.envoyes} appels envoyés"
        }
        val suite = buildList {
            if (b.differes > 0) add("${b.differes} saisi${if (b.differes > 1) "s" else ""} hors ligne, avec l'heure du geste")
            if (b.refuses.isNotEmpty()) add("refusé : " + b.refuses.distinct().joinToString(" ; "))
        }
        return if (suite.isEmpty()) "$base." else "$base (" + suite.joinToString(", ") + ")."
    }

    fun libelleErreur(code: String?): String = when (code) {
        "heure_future" -> "l'heure du téléphone est en avance : corrigez-la"
        "avant_la_sortie" -> "geste antérieur au début de la sortie"
        "apres_le_retour" -> "geste postérieur au retour"
        "etape_inconnue" -> "étape inconnue"
        "participant_inconnu" -> "participant étranger à la sortie"
        else -> "appel refusé"
    }

    fun libelleEnAttente(n: Int) = when (n) {
        0 -> "Rien en attente."
        1 -> "1 appel enregistré sur le téléphone, non envoyé."
        else -> "$n appels enregistrés sur le téléphone, non envoyés."
    }

    /** Absent : confirmation avant d'enregistrer, car l'écart déclenche la recherche de l'élève. */
    fun confirmation(nbAbsents: Int): String? =
        if (nbAbsents == 0) null else "$nbAbsents ${if (nbAbsents > 1) "élèves non comptés présents" else "élève non compté présent"} : enregistrer l'appel ?"
}

/** Événement de terrain déclaré par l'encadrant (VOY-186) : la direction le reçoit et décide de l'avis aux familles. */
@Serializable
data class SaisieTerrain(
    val type: String,
    val texte: String,
    @SerialName("nouvelle_heure_retour") val nouvelleHeureRetour: String? = null,
    @SerialName("proposer_avis") val proposerAvis: Boolean = false,
)

object TerrainVoyage {
    val TYPES = listOf(
        "point_situation" to "Point de situation",
        "retard_retour" to "Retard au retour",
        "incident_transport" to "Incident de transport",
        "incident_grave" to "Incident grave",
    )

    /** `null` tant que la saisie est incomplète (texte, ou heure « 19:30 » pour un retard). */
    fun saisie(type: String, texte: String, heure: String, jour: java.time.LocalDate): SaisieTerrain? {
        val t = texte.trim()
        if (t.isEmpty()) return null
        var retour: String? = null
        if (type == "retard_retour") {
            val h = runCatching { java.time.LocalTime.parse(heure.trim().replace('h', ':')) }.getOrNull() ?: return null
            retour = jour.atTime(h).atZone(java.time.ZoneId.of("Europe/Paris")).toInstant().toString()
        }
        return SaisieTerrain(type, t, retour, type == "retard_retour" || type == "incident_transport")
    }
}

suspend fun ApiClient.declarerTerrain(sortieId: String, saisie: SaisieTerrain, cle: String? = null) =
    envoyerSansReponse("POST", "/voyages/${ApiClient.seg(sortieId)}/terrain", json.encodeToString(SaisieTerrain.serializer(), saisie), cle = cle)

suspend fun ApiClient.ficheAppelVoyage(sortieId: String): Pair<FicheAppelVoyage, String> {
    val brut = getBrut("/voyages/${ApiClient.seg(sortieId)}/appel/fiche")
    return decoder(brut, FicheAppelVoyage.serializer()) to brut
}

/** Envoie un lot, avec une clé d'idempotence neuve : un lot change d'un essai à l'autre ; `cle_client` empêche tout doublon. */
suspend fun ApiClient.envoyerAppelsEtape(sortieId: String, lot: List<AppelEtapeSaisie>): List<ResultatAppelEtape> =
    post(
        "/voyages/${ApiClient.seg(sortieId)}/appels-etape",
        Json.encodeToString(ListSerializer(AppelEtapeSaisie.serializer()), lot),
        ListSerializer(ResultatAppelEtape.serializer()),
    )

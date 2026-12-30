package fr.scolia.mobile.app.ecrans

import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.OutlinedTextField
import fr.scolia.mobile.core.TerrainVoyage
import fr.scolia.mobile.core.declarerTerrain
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.toMutableStateList
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AppelsVoyage
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.FicheAppelVoyage
import fr.scolia.mobile.core.Voyages
import fr.scolia.mobile.core.ficheAppelVoyage
import fr.scolia.mobile.core.voyagesAVenir
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/**
 * Appel d'étape d'un voyage (socle 42, VOY-203), possible sans réseau : la fiche (étapes, participants attendus, contacts
 * d'urgence, adultes ; aucune donnée de santé) est gardée chiffrée sur le téléphone ; l'appel est noté avec sa clé et l'heure du
 * geste, puis part tout seul au retour du réseau, sans être compté deux fois. Les absents sont à retrouver tout de suite.
 */
@Composable
fun AppelsEtapeVoyage(modele: AppModele) {
    var sorties by remember { mutableStateOf<List<Pair<String, String>>>(emptyList()) }
    var ouverte by remember { mutableStateOf<String?>(null) }
    var horsLigne by remember { mutableStateOf(false) }
    var charge by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        try {
            val liste = modele.client!!.voyagesAVenir().filter { AppelsVoyage.appelPossible(it) }
            sorties = liste.map { it.id to it.titre }
            // Préparation : la fiche est prise tant que le réseau est là, pour le jour où il manquera.
            liste.forEach { v ->
                try {
                    val (f, brut) = modele.client!!.ficheAppelVoyage(v.id)
                    modele.garderFicheAppel(f, brut)
                } catch (e: ErreurApi.HorsLigne) {
                    throw e
                } catch (e: ErreurApi) {
                    // droit ou état refusé : pas de fiche pour cette sortie
                }
            }
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            horsLigne = true
            sorties = modele.fichesAppelEnCache()
        }
        // Les sorties terminées qui gardent un appel restent listées : on doit pouvoir le voir, le refaire ou l'abandonner.
        val titres = modele.fichesAppelEnCache().toMap()
        val vues = sorties.map { it.first }.toSet()
        sorties = sorties + modele.journalAppelsVoyage.sorties().filter { it !in vues }.map { it to (titres[it] ?: "Sortie terminée") }
        try {
            modele.envoyerAppelsVoyage()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            // Les appels restent gardés ; l'écran de la sortie dit l'erreur.
        }
        charge = true
    }
    if (!charge || sorties.isEmpty()) return
    Titre("Appel d'étape")
    if (horsLigne) Text("Hors ligne : la fiche gardée sur le téléphone sert à faire l'appel.", style = MaterialTheme.typography.bodySmall)
    sorties.forEach { (id, titre) ->
        OutlinedButton(
            onClick = { ouverte = if (ouverte == id) null else id },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("appel-voyage-$id"),
        ) { Text(if (ouverte == id) "Fermer l'appel : $titre" else "Faire l'appel : $titre") }
        if (ouverte == id) {
            AppelEtape(modele, id)
            SignalerTerrain(modele, id)
        }
    }
    HorizontalDivider()
}

@Composable
private fun AppelEtape(modele: AppModele, sortieId: String) {
    val portee = rememberCoroutineScope()
    var fiche by remember { mutableStateOf<FicheAppelVoyage?>(null) }
    var vieille by remember { mutableStateOf<Long?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var etape by remember { mutableStateOf<String?>(null) }
    val presents = remember { mutableListOf<String>().toMutableStateList() }
    var confirmer by remember { mutableStateOf(false) }
    var bilan by remember { mutableStateOf<String?>(null) }
    var aRetrouver by remember { mutableStateOf<List<String>>(emptyList()) }
    // Le journal n'est pas observable : `version` fait relire ce qui en vient.
    var version by remember { mutableIntStateOf(0) }
    var aAbandonner by remember { mutableStateOf<String?>(null) }

    suspend fun envoyer() {
        try {
            val e = modele.envoyerAppelsVoyage()
            e.bilans[sortieId]?.let { b ->
                bilan = AppelsVoyage.libelleBilan(b)
                aRetrouver = fiche?.participants?.filter { it.participantId in b.absentsIds }?.map { "${it.prenom} ${it.nom}" } ?: emptyList()
            }
            if (e.coupure) bilan = AppelsVoyage.MESSAGE_COUPURE
            e.erreur?.let { bilan = "Appel gardé sur le téléphone : ${it.message}" }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            bilan = "Appel gardé sur le téléphone : ${e.message}"
        } finally {
            version++
        }
    }

    LaunchedEffect(sortieId) {
        try {
            val (f, brut) = modele.client!!.ficheAppelVoyage(sortieId)
            modele.garderFicheAppel(f, brut)
            fiche = f
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
        } catch (e: CancellationException) {
            throw e
        } catch (e: ErreurApi.HorsLigne) {
            modele.ficheAppelEnCache(sortieId)?.let { fiche = it.first; vieille = it.second } ?: run { erreur = "Pas de réseau et aucune fiche sur le téléphone." }
        } catch (e: ErreurApi.Interdit) {
            erreur = "Information non disponible."
        } catch (e: ErreurApi.Introuvable) {
            erreur = "Information non disponible."
        } catch (e: ErreurApi.AppliTropAncienne) {
            MiseAJour.exiger(e.message)
        } catch (e: Exception) {
            modele.ficheAppelEnCache(sortieId)?.let { fiche = it.first; vieille = it.second } ?: run { erreur = e.message }
        }
        envoyer()
    }

    val f = fiche
    MessageErreur(erreur)
    val refuses = version.let { modele.journalAppelsVoyage.refuses(sortieId) }
    val enAttente = version.let { modele.journalAppelsVoyage.enAttente(sortieId).size }
    if (enAttente > 0 || f == null) Text(AppelsVoyage.libelleEnAttente(enAttente), style = MaterialTheme.typography.bodySmall)
    bilan?.let { Text(it, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }) }
    refuses.forEach { g ->
        Text("Appel du ${Voyages.jourHeure(g.saisie.faitLe)} (UTC) refusé : ${g.refus}. Il reste sur le téléphone.", color = MaterialTheme.colorScheme.error)
        if (f != null) {
            OutlinedButton(
                onClick = {
                    modele.journalAppelsVoyage.refaire(sortieId, g.saisie.cleClient, AppelsVoyage.attendus(f))
                    modele.enregistrerJournalAppelsVoyage(); version++; portee.launch { envoyer() }
                },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("appel-refaire"),
            ) { Text("Renvoyer avec la liste à jour") }
        }
        TextButton(onClick = { aAbandonner = g.saisie.cleClient }, modifier = Modifier.testTag("appel-abandonner")) { Text("Abandonner cet appel") }
    }
    aAbandonner?.let { cle ->
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { aAbandonner = null },
            title = { Text("Abandonner l'appel") },
            text = { Text("Cet appel sera effacé du téléphone et ne sera pas enregistré.") },
            confirmButton = {
                TextButton(onClick = { modele.journalAppelsVoyage.abandonner(sortieId, cle); modele.enregistrerJournalAppelsVoyage(); aAbandonner = null; version++ }) { Text("Abandonner") }
            },
            dismissButton = { TextButton(onClick = { aAbandonner = null }) { Text("Revenir") } },
        )
    }
    if (f == null) return
    vieille?.let { Text("Hors ligne : fiche du ${Voyages.jourHeure(java.time.Instant.ofEpochMilli(it).toString())}.", style = MaterialTheme.typography.bodySmall) }
    if (aRetrouver.isNotEmpty()) {
        Text("À retrouver tout de suite : " + aRetrouver.joinToString(", "), color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("appel-voyage-absents"))
    }
    f.pointRendezVous?.takeIf { it.isNotBlank() }?.let { Ligne("Rendez-vous", it) }
    Text("Étape")
    AppelsVoyage.etapesTriees(f).forEach { e ->
        OutlinedButton(
            onClick = { etape = e.id; presents.clear() },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("appel-etape-${e.id}"),
        ) { Text((if (etape == e.id) "✓ " else "") + e.type.ifBlank { "Étape ${e.ordre}" } + (e.lieu?.let { " · $it" } ?: "") + (if (e.appelRequis) " · appel requis" else "")) }
    }
    if (f.etapes.isEmpty()) Text("Aucune étape à appeler pour cette sortie.")
    val choisie = etape
    if (choisie != null) {
        Text("${presents.size} présent${if (presents.size > 1) "s" else ""} sur ${f.participants.size}", style = MaterialTheme.typography.titleSmall)
        OutlinedButton(
            onClick = { presents.clear(); presents.addAll(AppelsVoyage.attendus(f)) },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("appel-tous"),
        ) { Text("Tout le monde est là") }
        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
            f.participants.forEach { p ->
                val ici = p.participantId in presents
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 48.dp).toggleable(value = ici, role = Role.Checkbox) { if (ici) presents.remove(p.participantId) else presents.add(p.participantId) },
                ) {
                    Checkbox(checked = ici, onCheckedChange = null)
                    Column {
                        Text("${p.prenom} ${p.nom}")
                        if (!ici) {
                            p.contacts.forEach { c ->
                                Text("${c.relation} : ${c.prenom.orEmpty()} ${c.nom} ${c.telephone.orEmpty()}".trim(), style = MaterialTheme.typography.bodySmall)
                            }
                        }
                    }
                }
            }
        }
        Button(
            onClick = { if (AppelsVoyage.confirmation(AppelsVoyage.absents(f, presents).size) != null) confirmer = true else {
                modele.journalAppelsVoyage.noter(sortieId, choisie, presents.toList()); modele.enregistrerJournalAppelsVoyage()
                version++; etape = null; presents.clear(); portee.launch { envoyer() }
            } },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("appel-enregistrer"),
        ) { Text("Enregistrer l'appel") }
    }
    if (f.adultes.isNotEmpty()) {
        Text("Adultes de la sortie")
        f.adultes.forEach { Ligne("${it.prenom.orEmpty()} ${it.nom}".trim(), it.telephone, it.role) }
    }
    if (confirmer && choisie != null) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { confirmer = false },
            title = { Text("Absents à l'appel") },
            text = { Text((AppelsVoyage.confirmation(AppelsVoyage.absents(f, presents).size) ?: "") + " Les élèves non comptés présents seront signalés à la direction du voyage.") },
            confirmButton = {
                TextButton(
                    onClick = {
                        confirmer = false
                        modele.journalAppelsVoyage.noter(sortieId, choisie, presents.toList()); modele.enregistrerJournalAppelsVoyage()
                        version++; etape = null; presents.clear(); portee.launch { envoyer() }
                    },
                    modifier = Modifier.testTag("appel-confirmer"),
                ) { Text("Enregistrer") }
            },
            dismissButton = { TextButton(onClick = { confirmer = false }) { Text("Revenir") } },
        )
    }
}

/** VOY-186 : retard, incident ou point de situation depuis le terrain (en ligne ; la sortie doit être en cours). */
@Composable
private fun SignalerTerrain(modele: AppModele, sortieId: String) {
    val portee = rememberCoroutineScope()
    var type by remember { mutableStateOf<String?>(null) }
    var texte by remember { mutableStateOf("") }
    var heure by remember { mutableStateOf("") }
    var envoi by remember { mutableStateOf(false) }
    var retour by remember { mutableStateOf<String?>(null) }
    Text("Signaler à l'établissement", style = MaterialTheme.typography.titleSmall)
    TerrainVoyage.TYPES.forEach { (code, libelle) ->
        FilterChip(
            selected = type == code, onClick = { type = code }, label = { Text(libelle) },
            modifier = Modifier.heightIn(min = 48.dp).testTag("terrain-$code"),
        )
    }
    val choisi = type
    if (choisi != null) {
        OutlinedTextField(texte, { texte = it.take(2000) }, label = { Text("Ce qui se passe") }, modifier = Modifier.fillMaxWidth().testTag("terrain-texte"))
        if (choisi == "retard_retour") {
            OutlinedTextField(heure, { heure = it.take(5) }, label = { Text("Nouvelle heure de retour (19:30)") }, modifier = Modifier.fillMaxWidth().testTag("terrain-heure"))
        }
        val saisie = TerrainVoyage.saisie(choisi, texte, heure, java.time.LocalDate.now(java.time.ZoneId.of("Europe/Paris")))
        Button(
            enabled = saisie != null && !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("terrain-envoyer"),
            onClick = {
                val corps = saisie ?: return@Button
                envoi = true
                portee.launch {
                    try {
                        modele.cles.executer("terrain:$sortieId:${corps.type}:${corps.texte}") { k -> modele.client!!.declarerTerrain(sortieId, corps, k) }
                        retour = "Transmis à l'établissement."
                        type = null
                        texte = ""
                        heure = ""
                    } catch (e: ErreurApi.NonAuthentifie) {
                        modele.sessionPerdue()
                    } catch (e: ErreurApi.AppliTropAncienne) {
                        MiseAJour.exiger(e.message)
                    } catch (e: CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        retour = e.message
                    }
                    envoi = false
                }
            },
        ) { Text("Envoyer") }
    }
    retour?.let { Text(it, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }) }
}


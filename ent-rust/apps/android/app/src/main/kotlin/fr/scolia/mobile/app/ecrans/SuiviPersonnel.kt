package fr.scolia.mobile.app.ecrans

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import fr.scolia.mobile.core.CaptureBody
import fr.scolia.mobile.core.billetSortie
import fr.scolia.mobile.core.dossiersProtection
import fr.scolia.mobile.core.joindreCapture
import fr.scolia.mobile.core.validerIp
import fr.scolia.mobile.core.versionsIp
import java.io.File
import java.util.Base64
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import androidx.compose.material3.TextButton
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
import androidx.compose.material3.Checkbox
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ApiClient
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EleveLigne
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_SUIVI_PERSONNEL
import fr.scolia.mobile.core.SuiviPersonnel
import fr.scolia.mobile.core.agendaSuivi
import fr.scolia.mobile.core.cloturerDemande
import fr.scolia.mobile.core.demandesAtraiter
import fr.scolia.mobile.core.etatRdvSuivi
import fr.scolia.mobile.core.ficheEleve
import fr.scolia.mobile.core.lireDemande
import fr.scolia.mobile.core.lirePreoccupation
import fr.scolia.mobile.core.listerEleves
import fr.scolia.mobile.core.orienterPreoccupation
import fr.scolia.mobile.core.preoccupationsAtraiter
import fr.scolia.mobile.core.prendreDemande
import fr.scolia.mobile.core.prendrePreoccupation
import fr.scolia.mobile.core.repondreDemande
import fr.scolia.mobile.core.signalerPreoccupation
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** Nom d'un élève de la file (fiche allégée) ; « Élève » si le serveur ne le rend pas (élève protégé : 404, jamais d'indice). */
@Composable
private fun NomEleve(client: ApiClient, id: String) {
    val nom by produceState("Élève", id) {
        value = runCatching { client.ficheEleve(id).let { "${it.prenom} ${it.nom}" + (it.classe?.let { c -> " ($c)" } ?: "") } }.getOrDefault("Élève")
    }
    Text(nom, style = MaterialTheme.typography.titleMedium)
}

/**
 * Suivi des élèves, côté personnel (socle 36, SO10 mobile) : signaler une préoccupation, traiter les demandes et les
 * préoccupations adressées, tenir l'agenda. Aucune notification ni cache hors ligne : le texte ne reste pas sur l'appareil.
 * Le serveur est seul juge : un onglet dont le droit manque répond « refusé » et l'écran l'affiche.
 */
@Composable
fun EcranSuiviPersonnel(modele: AppModele) {
    var onglet by remember { mutableStateOf("signaler") }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Suivi des élèves")
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            listOf("signaler" to "Signaler", "traiter" to "À traiter", "agenda" to "Agenda").forEach { (code, libelle) ->
                FilterChip(
                    selected = onglet == code, onClick = { onglet = code },
                    label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp).testTag("suivi-onglet-$code"),
                )
            }
        }
        when (onglet) {
            "signaler" -> OngletSignaler(modele)
            "traiter" -> OngletTraiter(modele)
            else -> OngletAgenda(modele)
        }
    }
}

private fun gererErreur(modele: AppModele, e: Exception, suite: (String?) -> Unit) {
    when (e) {
        is ErreurApi.NonAuthentifie -> modele.sessionPerdue()
        is ErreurApi.AppliTropAncienne -> MiseAJour.exiger(e.message)
        is ErreurApi.HorsLigne -> suite("Pas de réseau : rien n'est parti. Réessaie, ce ne sera pas envoyé deux fois.")
        else -> suite(e.message)
    }
}

@Composable
private fun OngletSignaler(modele: AppModele) {
    val client = modele.client!!
    var recherche by remember { mutableStateOf("") }
    var trouves by remember { mutableStateOf<List<EleveLigne>>(emptyList()) }
    var eleve by remember { mutableStateOf<EleveLigne?>(null) }
    var cercle by remember { mutableStateOf("protection") }
    var origine by remember { mutableStateOf("direct") }
    var danger by remember { mutableStateOf(false) }
    var texte by remember { mutableStateOf(modele.brouillonPreoccupation()) }
    var envoyee by remember { mutableStateOf<String?>(null) }
    var tente by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var resultat by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()

    Text(SuiviPersonnel.RAPPEL, Modifier.testTag("suivi-rappel"))
    val r = resultat
    if (r != null) {
        Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("suivi-resultat")) {
            Text(r, Modifier.padding(16.dp), style = MaterialTheme.typography.titleMedium)
        }
    }
    envoyee?.let { CapturePreoccupation(modele, it) }
    MessageErreur(erreur)
    Text("Élève concerné", style = MaterialTheme.typography.titleMedium)
    val choisi = eleve
    if (choisi != null) {
        Text("${choisi.prenom} ${choisi.nom}" + (choisi.classe?.let { " ($it)" } ?: ""), Modifier.testTag("suivi-eleve-choisi"))
        OutlinedButton(onClick = { eleve = null }, Modifier.heightIn(min = 48.dp)) { Text("Changer d'élève") }
    } else {
        OutlinedTextField(
            recherche, { recherche = it }, label = { Text("Nom de l'élève") }, singleLine = true,
            modifier = Modifier.fillMaxWidth().testTag("suivi-recherche"),
        )
        Button(onClick = {
            portee.launch {
                try { trouves = client.listerEleves(recherche).eleves; erreur = null } catch (x: CancellationException) { throw x } catch (x: Exception) { gererErreur(modele, x) { erreur = it } }
            }
        }, Modifier.heightIn(min = 48.dp).testTag("suivi-chercher")) { Text("Chercher") }
        trouves.forEach { e ->
            OutlinedButton(onClick = { eleve = e }, Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("suivi-trouve-${e.id}")) {
                Text("${e.prenom} ${e.nom}" + (e.classe?.let { " ($it)" } ?: ""))
            }
        }
    }
    Text("À qui le confier ?", style = MaterialTheme.typography.titleMedium)
    SuiviPersonnel.DESTINATAIRES.forEach { (code, libelle) ->
        FilterChip(selected = cercle == code, onClick = { cercle = code }, label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp).testTag("suivi-cercle-$code"))
    }
    Text("D'où vient cette inquiétude ?", style = MaterialTheme.typography.titleMedium)
    SuiviPersonnel.ORIGINES.forEach { (code, libelle) ->
        FilterChip(selected = origine == code, onClick = { origine = code }, label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp).testTag("suivi-origine-$code"))
    }
    Row(verticalAlignment = Alignment.CenterVertically) {
        Checkbox(danger, { danger = it }, Modifier.testTag("suivi-danger"))
        Text("Danger immédiat (j'ai aussi appelé le 15 ou le 17)")
    }
    val e = SuiviPersonnel.erreurSignalement(eleve != null, texte)
    OutlinedTextField(
        texte, { texte = it; modele.garderBrouillonPreoccupation(it) }, label = { Text("Ce que j'ai vu ou entendu") },
        isError = tente && e != null, supportingText = { if (tente && e != null) Text(e) },
        minLines = 4, modifier = Modifier.fillMaxWidth().testTag("suivi-texte"),
    )
    Button(
        onClick = {
            tente = true
            val cible = eleve
            if (e == null && cible != null) {
                val corps = SuiviPersonnel.corpsSignalement(cible.id, origine, cercle, danger, texte)
                envoi = true
                portee.launch {
                    erreur = null
                    try {
                        envoyee = modele.cles.executer(SuiviPersonnel.intention(corps)) { k -> client.signalerPreoccupation(corps, k) }.id
                        modele.garderBrouillonPreoccupation("")
                        resultat = "C'est transmis. Seuls les destinataires choisis le liront."
                        texte = ""; danger = false; eleve = null; trouves = emptyList(); tente = false
                    } catch (x: CancellationException) { throw x } catch (x: Exception) { gererErreur(modele, x) { erreur = it } } finally { envoi = false }
                }
            }
        },
        enabled = !envoi, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("suivi-envoyer"),
    ) { Text("Transmettre") }
}

/**
 * Raccourci depuis une ligne d'appel (SO3) : l'élève et l'origine suivent, le texte part aux seuls destinataires choisis
 * et ne reste ni dans l'appel ni sur le téléphone.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun BoutonPreoccupation(modele: AppModele, eleveId: String, nom: String) {
    var ouvert by remember(eleveId) { mutableStateOf(false) }
    var cercle by remember(eleveId) { mutableStateOf("protection") }
    var danger by remember(eleveId) { mutableStateOf(false) }
    var texte by remember(eleveId) { mutableStateOf("") }
    var envoi by remember(eleveId) { mutableStateOf(false) }
    var tente by remember(eleveId) { mutableStateOf(false) }
    var parti by remember(eleveId) { mutableStateOf(false) }
    var erreur by remember(eleveId) { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()

    TextButton(onClick = { ouvert = true }, modifier = Modifier.heightIn(min = 48.dp).testTag("preoccupation-$eleveId")) { Text("Signaler une inquiétude") }
    if (!ouvert) return
    fun fermer() { ouvert = false; cercle = "protection"; danger = false; texte = ""; tente = false; parti = false; erreur = null }
    val manque = SuiviPersonnel.erreurSignalement(true, texte)

    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = { if (!envoi) fermer() },
        title = { Text(if (parti) "C'est transmis" else "Inquiétude : $nom") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (parti) {
                    Text("Seuls les destinataires choisis le liront.")
                } else {
                    Text(SuiviPersonnel.RAPPEL, style = MaterialTheme.typography.bodySmall)
                    SuiviPersonnel.DESTINATAIRES.forEach { (code, libelle) ->
                        FilterChip(selected = cercle == code, onClick = { cercle = code }, label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp))
                    }
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Checkbox(danger, { danger = it })
                        Text("Danger immédiat (j'ai aussi appelé le 15 ou le 17)")
                    }
                    OutlinedTextField(
                        texte, { texte = it }, label = { Text("Ce que j'ai vu ou entendu") },
                        isError = tente && manque != null, supportingText = { if (tente && manque != null) Text(manque) },
                        minLines = 4, modifier = Modifier.fillMaxWidth().testTag("preoccupation-texte"),
                    )
                    erreur?.let { Text(it, color = MaterialTheme.colorScheme.error) }
                }
            }
        },
        confirmButton = {
            if (parti) {
                TextButton(onClick = { fermer() }) { Text("Fermer") }
            } else {
                TextButton(
                    enabled = !envoi,
                    onClick = {
                        tente = true
                        if (manque != null) return@TextButton
                        val corps = SuiviPersonnel.corpsSignalement(eleveId, "appel", cercle, danger, texte)
                        envoi = true
                        portee.launch {
                            erreur = null
                            try {
                                modele.cles.executer(SuiviPersonnel.intention(corps)) { k -> modele.client!!.signalerPreoccupation(corps, k) }
                                parti = true
                            } catch (x: CancellationException) { throw x } catch (x: Exception) { gererErreur(modele, x) { erreur = it } } finally { envoi = false }
                        }
                    },
                ) { Text("Transmettre") }
            }
        },
        dismissButton = { if (!parti) TextButton(enabled = !envoi, onClick = { fermer() }) { Text("Annuler") } },
    )
}

@Composable
private fun OngletTraiter(modele: AppModele) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var detailDemande by remember { mutableStateOf<String?>(null) }
    var detailPreoc by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    fun agir(bloc: suspend () -> Unit) {
        portee.launch {
            try { erreur = null; bloc(); version++ } catch (x: CancellationException) { throw x } catch (x: Exception) { gererErreur(modele, x) { erreur = it } }
        }
    }
    MessageErreur(erreur)

    ValidationsIp(modele, version) { id -> agir { modele.cles.executer("suivi-ip-validation:$id:$version") { k -> client.validerIp(id, k) } } }

    Titre("Préoccupations")
    Chargeur("preoccupations-$version", modele::sessionPerdue, {
        Lecture(SuiviPersonnel.ordonnerPreoccupations(runCatching { client.preoccupationsAtraiter() }.getOrDefault(emptyList())), false, System.currentTimeMillis())
    }) { lignes, _ ->
        if (lignes.isEmpty()) Text("Aucune préoccupation à traiter.", Modifier.testTag("suivi-preoc-vide"))
        lignes.forEach { p ->
            Column(Modifier.testTag("preoc-${p.id}"), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                NomEleve(client, p.eleveId)
                Text(SuiviPersonnel.titrePreoccupation(p), color = if (p.dangerImmediat) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface)
                Text(SuiviPersonnel.statutPreoccupation(p), color = MaterialTheme.colorScheme.onSurfaceVariant)
                if (detailPreoc == p.id) {
                    Chargeur("preoc-detail-${p.id}-$version", modele::sessionPerdue, { Lecture(client.lirePreoccupation(p.id), false, System.currentTimeMillis()) }) { d, _ ->
                        Text(d.texte, Modifier.testTag("preoc-texte-${p.id}"))
                        d.complements.forEach { Text("+ $it", Modifier.padding(start = 8.dp)) }
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedButton(onClick = { detailPreoc = if (detailPreoc == p.id) null else p.id }, Modifier.heightIn(min = 48.dp).testTag("preoc-lire-${p.id}")) { Text(if (detailPreoc == p.id) "Masquer" else "Lire") }
                    if (p.priseLe == null) {
                        Button(onClick = { agir { modele.cles.executer("suivi-preoc-prise:${p.id}") { k -> client.prendrePreoccupation(p.id, k) } } }, Modifier.heightIn(min = 48.dp).testTag("preoc-prendre-${p.id}")) { Text("Je la prends") }
                    }
                }
                if (p.priseLe != null && p.orientationCode == null) {
                    Text("Orienter vers :")
                    SuiviPersonnel.ORIENTATIONS.filter { it.first != "sans_suite" }.forEach { (code, libelle) ->
                        OutlinedButton(
                            onClick = { agir { modele.cles.executer("suivi-preoc-orient:${p.id}:$code") { k -> client.orienterPreoccupation(p.id, SuiviPersonnel.corpsOrientation(code, null), k) } } },
                            Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("preoc-orienter-${p.id}-$code"),
                        ) { Text(libelle) }
                    }
                    SuiviPersonnel.MOTIFS_SANS_SUITE.forEach { (motif, libelle) ->
                        OutlinedButton(
                            onClick = { agir { modele.cles.executer("suivi-preoc-orient:${p.id}:sans_suite:$motif") { k -> client.orienterPreoccupation(p.id, SuiviPersonnel.corpsOrientation("sans_suite", motif), k) } } },
                            Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("preoc-sanssuite-${p.id}-$motif"),
                        ) { Text("Sans suite : $libelle") }
                    }
                }
            }
            HorizontalDivider()
        }
    }

    Titre("Demandes « parler à quelqu'un »")
    Chargeur("demandes-$version", modele::sessionPerdue, {
        Lecture(SuiviPersonnel.ordonnerDemandes(runCatching { client.demandesAtraiter() }.getOrDefault(emptyList())), false, System.currentTimeMillis())
    }) { lignes, _ ->
        if (lignes.isEmpty()) Text("Aucune demande à traiter.", Modifier.testTag("suivi-demande-vide"))
        lignes.forEach { d ->
            var reponse by remember(d.id) { mutableStateOf("") }
            var tenteRep by remember(d.id) { mutableStateOf(false) }
            Column(Modifier.testTag("dem-${d.id}"), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                NomEleve(client, d.eleveId)
                Text(SuiviPersonnel.titreDemande(d))
                Text(SuiviPersonnel.statutDemande(d), color = MaterialTheme.colorScheme.onSurfaceVariant)
                if (d.clotureeLe == null) {
                    if (detailDemande == d.id) {
                        Chargeur("dem-detail-${d.id}-$version", modele::sessionPerdue, { Lecture(client.lireDemande(d.id), false, System.currentTimeMillis()) }) { det, _ ->
                            Text(det.message ?: "(aucun message)", Modifier.testTag("dem-message-${d.id}"))
                            det.reponses.forEach { Text("« ${it.texte} »", Modifier.padding(start = 8.dp)) }
                        }
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedButton(onClick = { detailDemande = if (detailDemande == d.id) null else d.id }, Modifier.heightIn(min = 48.dp).testTag("dem-lire-${d.id}")) { Text(if (detailDemande == d.id) "Masquer" else "Lire") }
                        if (d.priseLe == null) {
                            Button(onClick = { agir { modele.cles.executer("suivi-dem-prise:${d.id}") { k -> client.prendreDemande(d.id, k) } } }, Modifier.heightIn(min = 48.dp).testTag("dem-prendre-${d.id}")) { Text("Je la prends") }
                        } else {
                            OutlinedButton(onClick = { agir { modele.cles.executer("suivi-dem-cloture:${d.id}") { k -> client.cloturerDemande(d.id, k) } } }, Modifier.heightIn(min = 48.dp).testTag("dem-cloturer-${d.id}")) { Text("Terminer") }
                        }
                    }
                    if (d.priseLe != null) {
                        val e = SuiviPersonnel.erreurReponse(reponse)
                        OutlinedTextField(
                            reponse, { reponse = it }, label = { Text("Ta réponse à l'élève") },
                            isError = tenteRep && e != null, supportingText = { if (tenteRep && e != null) Text(e) },
                            minLines = 2, modifier = Modifier.fillMaxWidth().testTag("dem-reponse-${d.id}"),
                        )
                        Button(onClick = {
                            tenteRep = true
                            if (e == null) {
                                val t = reponse.trim()
                                agir { modele.cles.executer("suivi-dem-reponse:${d.id}:$t") { k -> client.repondreDemande(d.id, t, k) }; reponse = ""; tenteRep = false }
                            }
                        }, Modifier.heightIn(min = 48.dp).testTag("dem-repondre-${d.id}")) { Text("Répondre") }
                    }
                }
            }
            HorizontalDivider()
        }
    }
}

@Composable
private fun OngletAgenda(modele: AppModele) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    var billets by remember { mutableStateOf(emptySet<String>()) }
    MessageErreur(erreur)
    Titre("Mes rendez-vous")
    Chargeur("agenda-$version", modele::sessionPerdue, {
        Lecture(SuiviPersonnel.ordonnerAgenda(runCatching { client.agendaSuivi() }.getOrDefault(emptyList())), false, System.currentTimeMillis())
    }) { rdvs, _ ->
        if (rdvs.isEmpty()) Text("Aucun rendez-vous.", Modifier.testTag("suivi-agenda-vide"))
        rdvs.forEach { r ->
            Column(Modifier.testTag("rdv-${r.id}"), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                NomEleve(client, r.eleveId)
                Text(SuiviPersonnel.libelleRdv(r))
                if (SuiviPersonnel.billetPossible(r)) {
                    if (r.id in billets) {
                        Text("Billet émis : l'appel affiche « sortie autorisée ».", Modifier.testTag("rdv-billet-emis-${r.id}"))
                    } else {
                        OutlinedButton(onClick = {
                            portee.launch {
                                try { erreur = null; modele.cles.executer("suivi-rdv-billet:${r.id}") { k -> client.billetSortie(r.id, k) }; billets = billets + r.id } catch (x: CancellationException) { throw x } catch (x: Exception) { gererErreur(modele, x) { erreur = it } }
                            }
                        }, Modifier.heightIn(min = 48.dp).testTag("rdv-billet-${r.id}")) { Text("Billet de sortie") }
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    SuiviPersonnel.etatsPossibles(r).forEach { (etat, libelle) ->
                        OutlinedButton(onClick = {
                            portee.launch {
                                try { erreur = null; modele.cles.executer("suivi-rdv-etat:${r.id}:$etat") { k -> client.etatRdvSuivi(r.id, etat, k) }; version++ } catch (x: CancellationException) { throw x } catch (x: Exception) { gererErreur(modele, x) { erreur = it } }
                            }
                        }, Modifier.heightIn(min = 48.dp).testTag("rdv-$etat-${r.id}")) { Text(libelle) }
                    }
                }
            }
            HorizontalDivider()
        }
    }
}

/** Validation d'une information préoccupante par le décideur de la cellule : lecture puis geste, sans copie sur l'appareil. */
@Composable
private fun ValidationsIp(modele: AppModele, version: Int, valider: (String) -> Unit) {
    val client = modele.client!!
    val droit by produceState(false) {
        value = runCatching { client.mesDroits().any { it.action == SuiviPersonnel.DROIT_VALIDER_IP } }.getOrDefault(false)
    }
    if (!droit) return
    var ouvert by remember { mutableStateOf<String?>(null) }
    Titre("Informations préoccupantes à valider")
    Chargeur("ip-a-valider-$version", modele::sessionPerdue, {
        Lecture(SuiviPersonnel.aValider(runCatching { client.dossiersProtection() }.getOrDefault(emptyList())), false, System.currentTimeMillis())
    }) { dossiers, _ ->
        if (dossiers.isEmpty()) Text("Rien à valider.", Modifier.testTag("suivi-ip-vide"))
        dossiers.forEach { d ->
            Column(Modifier.testTag("ip-${d.id}"), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                NomEleve(client, d.eleveId)
                Text(SuiviPersonnel.libelleNatureIp(d.nature))
                if (ouvert == d.id) {
                    Chargeur("ip-version-${d.id}-$version", modele::sessionPerdue, { Lecture(client.versionsIp(d.id), false, System.currentTimeMillis()) }) { versions, _ ->
                        versions.lastOrNull()?.let { Text(it.texte, Modifier.testTag("ip-texte-${d.id}")) }
                    }
                    Text(SuiviPersonnel.MESSAGE_VALIDATION_PASSKEY, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    Button(onClick = { valider(d.id) }, Modifier.heightIn(min = 48.dp).testTag("ip-valider-${d.id}")) { Text("Valider cette version") }
                } else {
                    OutlinedButton(onClick = { ouvert = d.id }, Modifier.heightIn(min = 48.dp).testTag("ip-lire-${d.id}")) { Text("Lire") }
                }
            }
            HorizontalDivider()
        }
    }
}

/** Photo jointe au signalement qui vient de partir (R-SOC34) : prise dans l'appli, jamais dans la galerie, effacée aussitôt lue. */
@Composable
private fun CapturePreoccupation(modele: AppModele, preoccupationId: String) {
    val contexte = LocalContext.current
    val portee = rememberCoroutineScope()
    val client = modele.client!!
    var message by remember(preoccupationId) { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val cible = remember { File(File(contexte.cacheDir, "factures").apply { mkdirs() }, "preoccupation.jpg") }
    val prise = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { ok ->
        if (!ok) {
            cible.delete()
        } else {
            envoi = true
            portee.launch {
                try {
                    val octets = withContext(Dispatchers.IO) { try { preparerImage(cible) } finally { cible.delete() } }
                    if (octets == null) {
                        message = "Image illisible."
                    } else {
                        val corps = CaptureBody("capture.jpg", Base64.getEncoder().encodeToString(octets))
                        modele.cles.executer("suivi-capture:$preoccupationId:${octets.contentHashCode()}") { k -> client.joindreCapture(preoccupationId, corps, k) }
                        message = "Photo jointe."
                    }
                } catch (x: CancellationException) { throw x } catch (x: Exception) { gererErreur(modele, x) { message = it } } finally { envoi = false }
            }
        }
    }
    fun photographier() = prise.launch(FileProvider.getUriForFile(contexte, "${contexte.packageName}.fichiers", cible))
    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { accordee ->
        if (accordee) photographier() else message = "L'accès à l'appareil photo est refusé."
    }
    OutlinedButton(
        enabled = !envoi,
        onClick = {
            if (ContextCompat.checkSelfPermission(contexte, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) photographier()
            else permission.launch(Manifest.permission.CAMERA)
        },
        modifier = Modifier.heightIn(min = 48.dp).testTag("suivi-capture"),
    ) { Text("Joindre une photo") }
    message?.let { Text(it, Modifier.testTag("suivi-capture-message")) }
}

/** Écran du module (registre). */
val ecranSuiviPersonnel = EcranDeclare(MODULE_SUIVI_PERSONNEL) { m, _, _ -> EcranSuiviPersonnel(m) }

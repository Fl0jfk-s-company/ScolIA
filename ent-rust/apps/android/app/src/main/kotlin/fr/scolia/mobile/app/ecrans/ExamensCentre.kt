package fr.scolia.mobile.app.ecrans

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ChaineEpreuveCentre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.ExamensCentre
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.TemoinPossible
import fr.scolia.mobile.core.ouvrirEnveloppesCentre
import fr.scolia.mobile.core.recevoirSujetsCentre
import fr.scolia.mobile.core.remettreCopiesCentre
import fr.scolia.mobile.core.suiviCentreExamens
import fr.scolia.mobile.core.tableauBordExamens
import fr.scolia.mobile.core.temoinsPossibles
import kotlinx.coroutines.launch
import java.time.LocalDate
import java.time.ZoneId

/** Déclaration de l'écran « Centre d'examen » (une ligne dans [RegistreEcrans]). */
val ecranExamensCentre = EcranDeclare(ExamensCentre.MODULE) { m, _, _ -> EcranExamensCentre(m) }

private fun <T> directCentre(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/**
 * Centre d'examen (socle 38, EX16) : la chaîne de garde des sujets nationaux. Sessions de centre, puis pour chaque épreuve
 * la réception des sujets, l'ouverture des enveloppes et la remise des copies, chacune avec deux témoins nommés. Chaque étape
 * est un procès-verbal enregistré seulement après un geste explicite ; le serveur impose l'ordre et juge les droits.
 */
@Composable
fun EcranExamensCentre(modele: AppModele) {
    var ouvert by remember { mutableStateOf<String?>(null) }
    if (ouvert != null) BackHandler { ouvert = null }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        val id = ouvert
        if (id == null) ListeSessions(modele) { ouvert = it } else SuiviVue(modele, id) { ouvert = null }
    }
}

@Composable
private fun ListeSessions(modele: AppModele, ouvrir: (String) -> Unit) {
    Titre("Centre d'examen")
    Chargeur("centre-sessions", modele::sessionPerdue, { directCentre(modele.client!!.tableauBordExamens()) }) { t, _ ->
        val l = ExamensCentre.sessionsCentre(t)
        if (l.isEmpty()) Text("Aucune session de centre d'examen.")
        l.forEach { s ->
            Ligne(ExamensCentre.libelleSession(s), s.problemes.joinToString(", ") { ExamensCentre.libelleProbleme(it) }, if (s.prete) "Prête" else "À compléter")
            OutlinedButton(
                onClick = { ouvrir(s.sessionId) },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("centre-ouvrir-${s.sessionId}"),
            ) { Text("Suivre la chaîne des sujets") }
            HorizontalDivider()
        }
    }
    Text("La réception des listes de l'autorité, la purge et les registres se font sur le web.", style = MaterialTheme.typography.bodySmall)
}

@Composable
private fun SuiviVue(modele: AppModele, id: String, retour: () -> Unit) {
    var version by remember { mutableIntStateOf(0) }
    var message by remember { mutableStateOf<String?>(null) }
    val fini: () -> Unit = { message = "Procès-verbal enregistré."; version++ }
    OutlinedButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp).testTag("centre-retour")) { Text("Retour aux sessions") }
    message?.let { Text(it, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("centre-message")) }
    Chargeur("centre-$id-$version", modele::sessionPerdue, { directCentre(modele.client!!.suiviCentreExamens(id)) }) { s, _ ->
        Titre(s.titre)
        Text("Du ${ExamensCentre.jour(s.du)} au ${ExamensCentre.jour(s.au)} · ${s.candidatsExterieurs} candidat(s) extérieur(s) · ${s.surveillantsConvoques} surveillant(s) convoqué(s)")
        if (s.purgee) Text("Session purgée : consultation seule.", color = MaterialTheme.colorScheme.error)
        if (s.epreuves.isEmpty()) Text("Aucune épreuve dans cette session.")
        s.epreuves.forEach { e -> EpreuveVue(modele, s.purgee, e, fini) }
    }
}

@Composable
private fun EpreuveVue(modele: AppModele, purgee: Boolean, e: ChaineEpreuveCentre, termine: () -> Unit) {
    var action by remember(e.epreuveId, e.etape) { mutableStateOf<String?>(null) }
    val prochaine = ExamensCentre.prochaineAction(e)
    Card(Modifier.fillMaxWidth().testTag("centre-epreuve-${e.epreuveId}")) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(e.libelle, style = MaterialTheme.typography.titleMedium)
            Text("Début : ${ExamensCentre.quand(e.debut)} · ${ExamensCentre.libelleEtape(e.etape)}")
            ExamensCentre.traces(e).forEach { Text(it, style = MaterialTheme.typography.bodyMedium) }
            if (prochaine != null && !purgee) {
                OutlinedButton(
                    onClick = { action = prochaine },
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("centre-action-${e.epreuveId}"),
                ) { Text(ExamensCentre.libelleAction(prochaine)) }
            }
        }
    }
    action?.let { PvDialogue(modele, it, e, { action = null }, termine) }
}

@Composable
private fun PvDialogue(modele: AppModele, action: String, e: ChaineEpreuveCentre, ferme: () -> Unit, termine: () -> Unit) {
    val maintenant = remember { java.time.ZonedDateTime.now(ZoneId.of("Europe/Paris")) }
    var jour by remember { mutableStateOf(LocalDate.from(maintenant).toString()) }
    var heure by remember { mutableStateOf("%02d:%02d".format(maintenant.hour, maintenant.minute)) }
    var coffre by remember { mutableStateOf("") }
    var intacts by remember { mutableStateOf<Boolean?>(null) }
    var observation by remember { mutableStateOf("") }
    var copies by remember { mutableStateOf("") }
    var remisA by remember { mutableStateOf("") }
    var recherche by remember { mutableStateOf("") }
    var candidats by remember { mutableStateOf<List<TemoinPossible>>(emptyList()) }
    var temoins by remember { mutableStateOf<List<TemoinPossible>>(emptyList()) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    val instant = ExamensCentre.instant(jour, heure)
    val avecTemoins = action != "bordereau"
    LaunchedEffect(recherche) {
        val r = ExamensCentre.recherche(recherche)
        candidats = if (!avecTemoins || r.length < 2) emptyList() else try {
            modele.client!!.temoinsPossibles(r)
        } catch (x: kotlinx.coroutines.CancellationException) {
            throw x
        } catch (x: Exception) {
            emptyList()
        }
    }
    val receptionCorps = if (action == "reception") ExamensCentre.corpsReception(instant, coffre, temoins) else null
    val ouvertureCorps = if (action == "ouverture") intacts?.let { ExamensCentre.corpsOuverture(instant, it, observation, temoins) } else null
    val bordereauCorps = if (action == "bordereau") ExamensCentre.corpsBordereau(instant, copies, remisA) else null
    val pret = receptionCorps != null || ouvertureCorps != null || bordereauCorps != null
    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = { if (!envoi) ferme() },
        title = { Text(ExamensCentre.libelleAction(action)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(e.libelle, style = MaterialTheme.typography.bodySmall)
                erreur?.let { Text(it, color = MaterialTheme.colorScheme.error) }
                OutlinedTextField(jour, { jour = it.take(10) }, label = { Text("Jour (AAAA-MM-JJ)") }, modifier = Modifier.fillMaxWidth().testTag("centre-jour"))
                OutlinedTextField(heure, { heure = it.take(5) }, label = { Text("Heure (HH:MM)") }, modifier = Modifier.fillMaxWidth().testTag("centre-heure"))
                if (instant == null) Text("Jour ou heure invalide.", color = MaterialTheme.colorScheme.error)
                when (action) {
                    "reception" -> OutlinedTextField(
                        coffre, { coffre = it.take(ExamensCentre.COFFRE_MAX) },
                        label = { Text("Coffre ou lieu de dépôt") }, modifier = Modifier.fillMaxWidth().testTag("centre-coffre"),
                    )
                    "ouverture" -> {
                        Text("Scellés", style = MaterialTheme.typography.bodySmall)
                        FilterChip(selected = intacts == true, onClick = { intacts = true }, label = { Text("Intacts") })
                        FilterChip(selected = intacts == false, onClick = { intacts = false }, label = { Text("Non intacts") })
                        OutlinedTextField(
                            observation, { observation = it.take(ExamensCentre.OBSERVATION_MAX) },
                            label = { Text(if (intacts == false) "Observation (obligatoire)" else "Observation (facultative)") },
                            modifier = Modifier.fillMaxWidth().testTag("centre-observation"),
                        )
                    }
                    else -> {
                        OutlinedTextField(copies, { copies = it.filter(Char::isDigit).take(4) }, label = { Text("Nombre de copies") }, modifier = Modifier.fillMaxWidth().testTag("centre-copies"))
                        OutlinedTextField(
                            remisA, { remisA = it.take(ExamensCentre.DESTINATAIRE_MAX) },
                            label = { Text("Remises à") }, modifier = Modifier.fillMaxWidth().testTag("centre-remis-a"),
                        )
                    }
                }
                if (avecTemoins) {
                    Text("Deux témoins, personnes distinctes (${temoins.size} / 2)", style = MaterialTheme.typography.bodySmall)
                    temoins.forEach { t ->
                        FilterChip(selected = true, onClick = { temoins = ExamensCentre.basculerTemoin(temoins, t) }, label = { Text(t.label) })
                    }
                    OutlinedTextField(recherche, { recherche = it.take(100) }, label = { Text("Chercher un témoin") }, modifier = Modifier.fillMaxWidth().testTag("centre-recherche"))
                    candidats.filter { c -> temoins.none { it.userId == c.userId } }.take(8).forEach { t ->
                        FilterChip(selected = false, onClick = { temoins = ExamensCentre.basculerTemoin(temoins, t) }, label = { Text(t.label + if (t.role.isNotBlank()) " · ${t.role}" else "") })
                    }
                }
                Text("Ce procès-verbal engage le centre : il ne se modifie pas après enregistrement.", style = MaterialTheme.typography.bodySmall)
            }
        },
        confirmButton = {
            TextButton(
                enabled = !envoi && pret,
                onClick = {
                    envoi = true
                    erreur = null
                    portee.launch {
                        var retour: String? = null
                        var reussi = false
                        try {
                            modele.cles.executer(ExamensCentre.intention(action, e.epreuveId)) { k ->
                                val c = modele.client!!
                                when {
                                    receptionCorps != null -> c.recevoirSujetsCentre(e.epreuveId, receptionCorps, k)
                                    ouvertureCorps != null -> c.ouvrirEnveloppesCentre(e.epreuveId, ouvertureCorps, k)
                                    else -> c.remettreCopiesCentre(e.epreuveId, bordereauCorps!!, k)
                                }
                            }
                            reussi = true
                        } catch (x: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (x: ErreurApi.AppliTropAncienne) {
                            MiseAJour.exiger(x.message)
                        } catch (x: kotlinx.coroutines.CancellationException) {
                            throw x
                        } catch (x: Exception) {
                            retour = x.message ?: "Le procès-verbal n'a pas été enregistré."
                        }
                        envoi = false
                        if (reussi) { ferme(); termine() } else erreur = retour
                    }
                },
                modifier = Modifier.testTag("centre-enregistrer"),
            ) { Text("Enregistrer le procès-verbal") }
        },
        dismissButton = { TextButton(enabled = !envoi, onClick = ferme) { Text("Annuler") } },
    )
}

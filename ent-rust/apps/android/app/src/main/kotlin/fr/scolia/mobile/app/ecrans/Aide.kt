package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.Aide
import fr.scolia.mobile.core.EtatService
import fr.scolia.mobile.core.FicheAide
import fr.scolia.mobile.core.IncidentService
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.Module
import fr.scolia.mobile.core.ParlerQuelquun
import fr.scolia.mobile.core.aide
import fr.scolia.mobile.core.chercherAide
import fr.scolia.mobile.core.etatService
import fr.scolia.mobile.core.marquerAide
import fr.scolia.mobile.core.reglerAlerteService

/** Écran « Aide » (une ligne dans [RegistreEcrans]). */
val ecranAide = EcranDeclare(Aide.MODULE) { m, _, _ -> EcranAide(m) }

/** Poser une question, voir l'état du service, suivre son parcours, lire les nouveautés. */
@Composable
fun EcranAide(modele: AppModele) {
    var saisie by remember { mutableStateOf("") }
    var question by remember { mutableStateOf("") }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedTextField(
            saisie, { saisie = it.take(200); if (it.isBlank()) question = "" },
            label = { Text("Comment faire pour… ?") }, singleLine = true,
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            keyboardActions = KeyboardActions(onSearch = { question = saisie.trim() }),
            modifier = Modifier.fillMaxWidth().testTag("aide-question"),
        )
        Button({ question = saisie.trim() }, Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("aide-chercher"), enabled = saisie.isNotBlank()) { Text("Chercher") }
        if (question.isNotEmpty()) {
            Chargeur("aide-q:$question", modele::sessionPerdue, { Lecture(modele.client!!.chercherAide(question), false, System.currentTimeMillis()) }) { l, _ ->
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (l.isEmpty()) Text(Aide.RIEN_TROUVE, Modifier.testTag("aide-vide"))
                    l.forEach { Fiche(modele, it) }
                }
            }
            HorizontalDivider()
        }
        SectionEtatService(modele)
        HorizontalDivider()
        Chargeur("aide", modele::sessionPerdue, { Lecture(modele.client!!.aide(), false, System.currentTimeMillis()) }) { a, recharger ->
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                a.nouveautes.filter { !it.vue }.forEach { n ->
                    Titre("Quoi de neuf")
                    n.notes.forEach { Text(it) }
                    val portee = rememberCoroutineScope()
                    TextButton(
                        { geste(modele, portee, {}, {}) { modele.client!!.marquerAide(Aide.codeNouveaute(n.version)); recharger() } },
                        Modifier.heightIn(min = 48.dp),
                    ) { Text("J'ai lu") }
                }
                if (a.parcours.isNotEmpty()) {
                    Titre("Prise en main")
                    Text(Aide.avancement(a.parcours), style = MaterialTheme.typography.bodySmall)
                    a.parcours.forEach { Fiche(modele, it) }
                }
                Titre("Toutes les fiches")
                a.fiches.forEach { Fiche(modele, it) }
            }
        }
    }
}

/** Une fiche repliée ; l'ouvrir la marque lue. */
@Composable
private fun Fiche(modele: AppModele, f: FicheAide, ouverteDAbord: Boolean = false) {
    var ouverte by remember(f.code) { mutableStateOf(ouverteDAbord) }
    var lue by remember(f.code) { mutableStateOf(f.lue) }
    val portee = rememberCoroutineScope()
    Card(Modifier.fillMaxWidth().testTag("fiche-${f.code}")) {
        Column(Modifier.padding(horizontal = 12.dp, vertical = 4.dp)) {
            TextButton({
                ouverte = !ouverte
                if (ouverte && !lue) {
                    lue = true
                    geste(modele, portee, {}, {}) { modele.client!!.marquerAide(f.code) }
                }
            }, Modifier.fillMaxWidth().heightIn(min = 48.dp).semantics { contentDescription = f.titre + if (ouverte) ", ouverte" else ", fermée" }) {
                Text(f.titre + if (lue) " (lue)" else "", Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
            }
            if (ouverte) {
                f.etapes.forEachIndexed { i, e -> Text("${i + 1}. $e", Modifier.padding(bottom = 4.dp)) }
                f.astuce?.let { Text(it, Modifier.padding(bottom = 8.dp), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant) }
            }
        }
    }
}

/** Le « ? » en haut de chaque écran : ses fiches, sans quitter ce que l'on fait. */
@Composable
fun AideDeLEcran(modele: AppModele, module: Module, toutVoir: () -> Unit, fermer: () -> Unit) {
    val ecran = Aide.ecranWeb(module.name)
    AlertDialog(
        onDismissRequest = fermer,
        title = { Text("Aide : ${module.titre}") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()).testTag("aide-ecran"), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (ecran == null) {
                    Text(Aide.RIEN_ICI)
                } else {
                    Chargeur("aide-ecran:$ecran", modele::sessionPerdue, { Lecture(modele.client!!.chercherAide("", ecran), false, System.currentTimeMillis()) }) { l, _ ->
                        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            if (l.isEmpty()) Text(Aide.RIEN_ICI)
                            l.forEachIndexed { i, f -> Fiche(modele, f, ouverteDAbord = i == 0) }
                        }
                    }
                }
            }
        },
        confirmButton = { TextButton(fermer) { Text("Fermer") } },
        dismissButton = { TextButton(toutVoir) { Text("Toute l'aide") } },
    )
}

@Composable
private fun SectionEtatService(modele: AppModele) {
    Titre("État du service")
    Chargeur("etat-service", modele::sessionPerdue, { Lecture(modele.client!!.etatService(), false, System.currentTimeMillis()) }) { e, recharger ->
        Column(Modifier.testTag("etat-service"), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Aide.avis(e.avis)?.let { a ->
                Text(a, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.titleMedium)
                e.avis!!.eleves.forEach { Ligne(it.eleve, it.classe) }
            }
            if (e.enCours.isEmpty()) Text(Aide.TOUT_VA_BIEN)
            e.enCours.forEach { Incident(it) }
            e.maintenances.forEach { Ligne("Maintenance prévue", "${Aide.creneau(it)} · ${it.description}") }
            if (e.passes.isNotEmpty()) {
                var voir by remember { mutableStateOf(false) }
                TextButton({ voir = !voir }, Modifier.heightIn(min = 48.dp)) { Text(if (voir) "Masquer les incidents passés" else "Voir les incidents passés") }
                if (voir) e.passes.forEach { Incident(it) }
            }
            if (e.peutAlerter) Alerte(modele, e, recharger)
        }
    }
}

@Composable
private fun Alerte(modele: AppModele, e: EtatService, recharger: () -> Unit) {
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    val libelle = "M'écrire à chaque incident"
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(libelle, Modifier.weight(1f))
        Switch(
            e.alerte, { v -> geste(modele, portee, { envoi = it }, { erreur = it }) { modele.client!!.reglerAlerteService(v); recharger() } },
            enabled = !envoi, modifier = Modifier.semantics { contentDescription = libelle }.testTag("etat-service-alerte"),
        )
    }
    MessageErreur(erreur)
}

@Composable
private fun Incident(i: IncidentService) {
    Column(Modifier.padding(vertical = 4.dp)) {
        Text(i.titre, style = MaterialTheme.typography.titleMedium)
        Text(Aide.detail(i), style = MaterialTheme.typography.bodySmall)
        i.points.forEach { p -> Text("${ParlerQuelquun.dateHeure(p.le)} : ${p.texte}") }
        i.compteRendu?.let { Text(it) }
    }
}

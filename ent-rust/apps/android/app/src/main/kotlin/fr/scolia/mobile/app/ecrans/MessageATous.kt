package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.*
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

// Socle 8 : envoyer un message à tous depuis le téléphone. Toujours un aperçu avant la confirmation.

val ecranMessageATous = EcranDeclare(MessageATous.MODULE) { m, _, _ -> EcranMessageATous(m) }

@Composable
fun EcranMessageATous(modele: AppModele) {
    var titre by remember { mutableStateOf("") }
    var texte by remember { mutableStateOf("") }
    var parClasse by remember { mutableStateOf(false) }
    var classe by remember { mutableStateOf<ClasseDiffusion?>(null) }
    var cible by remember { mutableStateOf("familles") }
    var push by remember { mutableStateOf(true) }
    var email by remember { mutableStateOf(true) }
    var sms by remember { mutableStateOf(false) }
    var sansDonnee by remember { mutableStateOf(false) }
    var apercu by remember { mutableStateOf<DiffusionPreparee?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var version by remember { mutableStateOf(0) }
    var envoi by remember { mutableStateOf(false) }
    var aConfirmer by remember { mutableStateOf<DiffusionPreparee?>(null) }
    var suivi by remember { mutableStateOf<Pair<String, SuiviLecture>?>(null) }
    val portee = rememberCoroutineScope()

    fun agir(geste: suspend () -> Unit) {
        envoi = true
        portee.launch {
            erreur = executerGeste(modele, MessageATous.MESSAGE_COUPURE) { geste() }
            envoi = false
            version++
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Message à tous")
        OutlinedTextField(titre, { titre = it; apercu = null }, label = { Text("Titre") }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("diffusion-titre"))
        OutlinedTextField(texte, { texte = it; apercu = null }, label = { Text("Message") }, minLines = 3, modifier = Modifier.fillMaxWidth().testTag("diffusion-texte"))
        Text("Envoyer à", style = MaterialTheme.typography.titleMedium)
        FilterChip(selected = !parClasse, onClick = { parClasse = false; apercu = null }, label = { Text("Tout l'établissement") }, modifier = Modifier.heightIn(min = 48.dp))
        FilterChip(selected = parClasse, onClick = { parClasse = true; apercu = null }, label = { Text("Les familles d'une classe") }, modifier = Modifier.heightIn(min = 48.dp))
        Text(if (parClasse) "Quelle classe" else "Destinataires", style = MaterialTheme.typography.titleMedium)
        if (parClasse) Chargeur("diffusion-classes", modele::sessionPerdue, {
            Lecture(modele.client!!.classesPourDiffusion(java.time.LocalDate.now().toString()), false, System.currentTimeMillis())
        }) { liste, _ ->
            liste.forEach { c ->
                FilterChip(selected = classe?.id == c.id, onClick = { classe = c; apercu = null }, label = { Text(c.libelle) }, modifier = Modifier.heightIn(min = 48.dp))
            }
        } else MessageATous.CIBLES.forEach { (code, libelle) ->
            FilterChip(selected = cible == code, onClick = { cible = code; apercu = null }, label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp))
        }
        Text("En plus de l'ENT", style = MaterialTheme.typography.titleMedium)
        listOf(
            Triple("Notification mobile", push, { push = !push }),
            Triple("E-mail", email, { email = !email }),
            Triple("SMS", sms, { sms = !sms }),
            Triple("Aucune donnée sensible : envoyer le texte en entier", sansDonnee, { sansDonnee = !sansDonnee }),
        ).forEach { (libelle, coche, basculer) ->
            Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(role = Role.Checkbox) { basculer(); apercu = null }, verticalAlignment = Alignment.CenterVertically) {
                Checkbox(checked = coche, onCheckedChange = null)
                Text(libelle, Modifier.padding(start = 8.dp))
            }
        }
        MessageErreur(erreur)
        OutlinedButton(
            enabled = !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("diffusion-apercu"),
            onClick = {
                erreur = MessageATous.erreur(titre, texte, classe != null, parClasse)
                if (erreur == null) {
                    val corps = DemandeDiffusion(
                        titre.trim(), texte.trim(), if (parClasse) "classe" else "etablissement", if (parClasse) classe?.id else null,
                        if (parClasse) "familles" else cible, push, email, sms, sansDonnee,
                    )
                    agir { apercu = modele.client!!.apercuDiffusion(corps) }
                }
            },
        ) { Text("Voir l'aperçu") }
        apercu?.let { a ->
            Text("${MessageATous.personnes(a.nbPersonnes)}, ${a.nbExclus} exclue(s), ${a.nbNonJoignables} sans moyen de contact.", Modifier.testTag("diffusion-resume"))
            Text("Hors de l'ENT, on lira : « ${a.texteExterne} »")
            if (a.remiseSimulee) Text("Aucun SMS, e-mail ni notification ne part encore : le message se lira dans l'ENT.")
            if (a.quatreYeux) Text("Une deuxième personne devra valider.")
            (a.bloquants + a.avertissements).forEach { Text(MessageATous.libelleBlocage(it), color = MaterialTheme.colorScheme.error) }
            Button(enabled = !envoi && a.bloquants.isEmpty(), modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("diffusion-confirmer"), onClick = { aConfirmer = a }) { Text("Confirmer l'envoi") }
        }
        Text("Messages préparés", style = MaterialTheme.typography.titleMedium)
        Chargeur("diffusions-$version", modele::sessionPerdue, {
            Lecture(modele.client!!.diffusionsPreparees(), false, System.currentTimeMillis())
        }) { liste, _ ->
            if (liste.isEmpty()) Text("Aucun message.")
            liste.forEach { d ->
                Text(d.titre, style = MaterialTheme.typography.titleSmall)
                Text("${MessageATous.libelleStatut(d.statut)} · ${MessageATous.personnes(d.nbPersonnes)}")
                if (MessageATous.aRelire(d.statut)) Text(d.texte, Modifier.testTag("diffusion-texte-${d.id}"))
                suivi?.takeIf { it.first == d.id }?.second?.let { s ->
                    Text("${s.transmis} envoyé(s), ${s.lus} lu(s), ${s.nonLus} non lu(s), ${s.nonJoignables} sans moyen de contact.")
                    if (s.relancable) TextButton(onClick = { agir { modele.client!!.gesteDiffusion(d.id, "relancer") } }) { Text("Relancer les non-lecteurs") }
                }
                if (d.statut == "apercu") TextButton(onClick = { aConfirmer = d }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Confirmer") }
                MessageATous.gestes(d.statut, d.peutValider).forEach { (geste, libelle) ->
                    TextButton(onClick = { if (geste == "valider") aConfirmer = d else agir { modele.client!!.gesteDiffusion(d.id, geste) } }, modifier = Modifier.heightIn(min = 48.dp).testTag("diffusion-$geste-${d.id}")) { Text(libelle) }
                }
                if (MessageATous.termine(d.statut)) TextButton(
                    onClick = { portee.launch { erreur = executerGeste(modele, MessageATous.MESSAGE_COUPURE) { suivi = d.id to modele.client!!.suiviDiffusion(d.id) } } },
                    modifier = Modifier.heightIn(min = 48.dp),
                ) { Text("Qui a lu ?") }
                HorizontalDivider()
            }
        }
    }
    aConfirmer?.let { d ->
        Confirmation("Envoyer ce message ?", "${d.titre} : ${MessageATous.personnes(d.nbPersonnes)}.\n\n${d.texte}", "Envoyer", "diffusion-envoyer", { aConfirmer = null }) {
            aConfirmer = null
            agir {
                if (d.statut == "en_attente_validation") modele.cles.executer("diffusion-valider:${d.id}") { k -> modele.client!!.gesteDiffusion(d.id, "valider", k) }
                else modele.cles.executer("diffusion-confirmer:${d.id}") { k -> modele.client!!.confirmerDiffusion(d.id, d.empreinte, k) }
                if (apercu?.id == d.id) { apercu = null; titre = ""; texte = "" }
            }
        }
    }
}

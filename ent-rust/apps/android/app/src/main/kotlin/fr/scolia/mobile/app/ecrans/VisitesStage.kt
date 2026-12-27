package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.VisiteAFaire
import fr.scolia.mobile.core.VisitesStage
import fr.scolia.mobile.core.compteRenduVisite
import fr.scolia.mobile.core.mesStagiaires
import fr.scolia.mobile.core.prevoirVisite
import fr.scolia.mobile.core.visitesAFaire
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import java.time.LocalDate

/** Mes stagiaires (référent) : les visites à faire de chacun et la saisie du compte rendu. */
@Composable
fun EcranVisitesStage(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mes stagiaires")
        Chargeur("mes-stagiaires", modele::sessionPerdue, {
            Lecture(client.mesStagiaires() to client.visitesAFaire(), false, System.currentTimeMillis())
        }) { (stagiaires, visites), recharger ->
            if (stagiaires.isEmpty()) Text("Aucun stagiaire à suivre.", Modifier.testTag("stagiaires-vide"))
            stagiaires.forEach { s ->
                Ligne(s.eleve, s.organisme, modifier = Modifier.testTag("stagiaire-${s.stageId}"))
                visites.filter { it.stageId == s.stageId }.forEach { v -> CarteVisite(modele, v, recharger) }
                HorizontalDivider()
            }
        }
    }
}

@Composable
private fun CarteVisite(modele: AppModele, v: VisiteAFaire, recharger: () -> Unit) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    val id = v.visiteId
    var ouvert by rememberSaveable(v.stageId, v.typeVisite, id) { mutableStateOf(false) }
    // Gardé à la rotation : le compte rendu tapé ne se perd pas avant l'envoi.
    var texte by rememberSaveable(v.stageId, id) { mutableStateOf("") }
    var present by rememberSaveable(v.stageId, id) { mutableStateOf<Boolean?>(null) }
    var securite by rememberSaveable(v.stageId, id) { mutableStateOf<Boolean?>(null) }
    var erreur by remember(v.stageId, id) { mutableStateOf<String?>(null) }
    var enCours by remember(v.stageId, id) { mutableStateOf(false) }
    fun envoyer(action: suspend () -> Unit) {
        enCours = true
        erreur = null
        portee.launch {
            try {
                action()
                recharger()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                erreur = e.message
            }
            enCours = false
        }
    }
    Text(VisitesStage.detail(v))
    if (id == null) {
        OutlinedButton(
            { envoyer { client.prevoirVisite(v.stageId, v.typeVisite, LocalDate.now().toString()) } },
            Modifier.fillMaxWidth().testTag("visite-prevoir"),
            enabled = !enCours,
        ) { Text("Prévoir aujourd'hui") }
    } else {
        OutlinedButton({ ouvert = !ouvert }, Modifier.fillMaxWidth().testTag("visite-saisir")) { Text("Saisir le compte rendu") }
        if (ouvert) {
            OutlinedTextField(texte, { texte = it }, Modifier.fillMaxWidth().testTag("visite-texte"), label = { Text("Compte rendu") })
            OuiNon("Élève présent", present) { present = it }
            OuiNon("Sécurité correcte", securite) { securite = it }
            Button(
                onClick = { envoyer { client.compteRenduVisite(v.stageId, id, texte, present, securite) } },
                enabled = !enCours && texte.isNotBlank(),
                modifier = Modifier.fillMaxWidth().testTag("visite-envoyer"),
            ) { Text("Enregistrer") }
        }
    }
    MessageErreur(erreur)
}

/** Non constaté, oui, non : un appui fait défiler. */
@Composable
private fun OuiNon(libelle: String, valeur: Boolean?, choisir: (Boolean?) -> Unit) {
    val (texte, suivant) = when (valeur) {
        null -> "non constaté" to true
        true -> "oui" to false
        false -> "non" to null
    }
    OutlinedButton({ choisir(suivant) }, Modifier.fillMaxWidth()) { Text("$libelle : $texte") }
}

val ecranVisitesStage = EcranDeclare(VisitesStage.MODULE) { m, _, _ -> EcranVisitesStage(m) }

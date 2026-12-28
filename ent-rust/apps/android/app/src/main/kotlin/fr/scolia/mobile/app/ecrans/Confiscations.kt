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

// Socle 13 : objets confisqués, notés sur le vif puis rendus.

val ecranConfiscations = EcranDeclare(Confiscations.MODULE) { m, c, _ -> EcranConfiscations(m, c.espace.punit) }

@Composable
fun EcranConfiscations(modele: AppModele, peutConfisquer: Boolean) {
    var eleve by remember { mutableStateOf<EleveCherche?>(null) }
    var objet by remember { mutableStateOf("telephone") }
    var remise by remember { mutableStateOf("eleve_fin_journee") }
    var description by remember { mutableStateOf("") }
    var erreur by remember { mutableStateOf<String?>(null) }
    var version by remember { mutableStateOf(0) }
    var envoi by remember { mutableStateOf(false) }
    var aRendre by remember { mutableStateOf<ObjetConfisque?>(null) }
    val portee = rememberCoroutineScope()

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Objets confisqués")
        if (peutConfisquer) {
            ChoixEleve(modele, eleve, { eleve = it }, "confiscation")
            Confiscations.OBJETS.forEach { (code, libelle) ->
                FilterChip(selected = objet == code, onClick = { objet = code }, label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp))
            }
            Text("Sera rendu", style = MaterialTheme.typography.titleMedium)
            Confiscations.REMISES.forEach { (code, libelle) ->
                FilterChip(selected = remise == code, onClick = { remise = code }, label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp))
            }
            OutlinedTextField(description, { description = it }, label = { Text(if (Confiscations.descriptionObligatoire(objet)) "Description" else "Description (facultatif)") }, modifier = Modifier.fillMaxWidth())
            MessageErreur(erreur)
            Button(
                enabled = !envoi,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("confiscation-envoyer"),
                onClick = {
                    erreur = Confiscations.erreur(eleve?.id, objet, description)
                    val e = eleve
                    if (erreur == null && e != null) {
                        val corps = SaisieConfiscation(e.id, objet, description.trim().ifEmpty { null }, remise)
                        envoi = true
                        portee.launch {
                            erreur = executerGeste(modele, Confiscations.MESSAGE_COUPURE) {
                                modele.cles.executer(Confiscations.intention(corps)) { k -> modele.client!!.confisquerObjet(corps, k) }
                                eleve = null
                                description = ""
                            }
                            envoi = false
                            version++
                        }
                    }
                },
            ) { Text("Noter la confiscation") }
        } else MessageErreur(erreur)
        Text("À rendre", style = MaterialTheme.typography.titleMedium)
        Chargeur("confiscations-$version", modele::sessionPerdue, {
            Lecture(modele.client!!.objetsConfisques(), false, System.currentTimeMillis())
        }) { liste, _ ->
            if (liste.isEmpty()) Text("Aucun objet en attente.")
            liste.forEach { o ->
                Text("${o.eleveNom} · ${Confiscations.libelleObjet(o.objet)}", style = MaterialTheme.typography.titleSmall)
                Text(listOfNotNull(o.description, "le ${Sorties.dateHeure(o.confisqueLe)}", Confiscations.libelleRemise(o.remisePrevue)).joinToString(" · "))
                TextButton(onClick = { aRendre = o }, modifier = Modifier.heightIn(min = 48.dp).testTag("confiscation-rendre-${o.id}")) { Text("Rendre") }
                HorizontalDivider()
            }
        }
    }
    aRendre?.let { o ->
        Confirmation("Objet rendu ?", "${Confiscations.libelleObjet(o.objet)} de ${o.eleveNom}. ${Confiscations.libelleRemise(o.remisePrevue)}.", "Rendre", "confiscation-confirmer", { aRendre = null }) {
            aRendre = null
            val aQui = o.remisePrevue
            portee.launch {
                erreur = executerGeste(modele, Confiscations.MESSAGE_COUPURE) {
                    modele.cles.executer("confiscation-rendre:${o.id}:$aQui") { k -> modele.client!!.rendreObjet(o.id, aQui, k) }
                }
                version++
            }
        }
    }
}

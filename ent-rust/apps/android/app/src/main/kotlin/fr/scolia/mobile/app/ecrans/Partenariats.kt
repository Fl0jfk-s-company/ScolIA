package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.InscriptionPartenaire
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.Partenariats
import fr.scolia.mobile.core.annulerPartenariat
import fr.scolia.mobile.core.partenariatsFamille
import kotlinx.coroutines.launch

/** Offres partenaires : suivre les inscriptions de ses enfants, annuler après confirmation. */
@Composable
fun EcranPartenariats(modele: AppModele) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var erreur by remember { mutableStateOf<String?>(null) }
    var aAnnuler by remember { mutableStateOf<InscriptionPartenaire?>(null) }
    Chargeur("partenariats", modele::sessionPerdue, { Lecture(client.partenariatsFamille(), false, System.currentTimeMillis()) }) { d, recharger ->
        Column(Modifier.verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Titre("Offres partenaires")
            erreur?.let { MessageErreur(it) }
            if (d.inscriptions.isEmpty()) Text("Aucune inscription.")
            d.inscriptions.forEach { i ->
                Card(Modifier.fillMaxWidth()) {
                    Column(Modifier.padding(12.dp)) {
                        Text("${i.eleve} : ${i.offre}", style = MaterialTheme.typography.titleMedium)
                        Text("${Partenariats.statut(i.statut)} · ${Partenariats.paiement(i.paiement)}")
                        if (i.note.isNotEmpty()) Text(i.note)
                        if (Partenariats.annulable(i.statut)) TextButton(onClick = { aAnnuler = i }) { Text("Annuler l'inscription") }
                    }
                }
            }
            val ouvertes = d.offres.filter { it.offre.ouverte }
            if (ouvertes.isNotEmpty()) {
                Text("Offres ouvertes (inscription sur le web)", style = MaterialTheme.typography.titleMedium)
                ouvertes.forEach { Text("${it.offre.titre} ${it.offre.resume}") }
            }
        }
        aAnnuler?.let { i ->
            AlertDialog(
                onDismissRequest = { aAnnuler = null },
                properties = DIALOGUE_SECURISE,
                title = { Text("Annuler l'inscription ?") },
                text = { Text("${i.eleve} : ${i.offre}") },
                confirmButton = {
                    TextButton(onClick = {
                        aAnnuler = null
                        erreur = null
                        portee.launch {
                            try {
                                client.annulerPartenariat(i.id)
                                recharger()
                            } catch (x: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (x: ErreurApi) {
                                erreur = x.message
                            }
                        }
                    }) { Text("Confirmer") }
                },
                dismissButton = { TextButton(onClick = { aAnnuler = null }) { Text("Retour") } },
            )
        }
    }
}

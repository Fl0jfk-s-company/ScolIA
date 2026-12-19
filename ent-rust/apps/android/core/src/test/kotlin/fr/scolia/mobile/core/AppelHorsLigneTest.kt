package fr.scolia.mobile.core

import kotlinx.serialization.json.Json
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull

/** Appel hors ligne (socle 12, AS10) : journal local et bilan d'envoi. */
class AppelHorsLigneTest {
    private fun journal(): JournalAppelHorsLigne {
        var n = 0
        return JournalAppelHorsLigne({ "op-${++n}" }, { "2026-10-12T08:04:00Z" })
    }

    @Test
    fun les_gestes_sont_notes_dans_l_ordre_sans_doublon_immediat() {
        val j = journal()
        j.noter("a1", "e1", "absent", 3)
        j.noter("a1", "e1", "absent", 3)
        j.noter("a1", "e2", "retard", 1, minutes = 7)
        j.noter("a1", "e1", "present", 3)
        assertEquals(listOf("op-1", "op-2", "op-3"), j.enAttente("a1").map { it.operationId })
        assertEquals(3, j.nbEnAttente())
        assertEquals("3 gestes enregistrés sur le téléphone, non envoyés.", AppelHorsLigne.libelleEnAttente(j.nbEnAttente()))
        assertEquals("Rien en attente.", AppelHorsLigne.libelleEnAttente(0))
    }

    @Test
    fun le_lot_part_en_json_et_la_reponse_vide_le_journal() {
        val j = journal()
        assertNull(j.corps("a1"))
        j.noter("a1", "e1", "absent", 3)
        j.noter("a1", "e2", "localise", null, lieuCode = "infirmerie")
        val corps = assertNotNull(j.corps("a1", valider = true, confirmeNonPointes = true))
        val texte = Json.encodeToString(LotAppelBody.serializer(), corps)
        assertEquals(true, texte.contains("\"operation_id\":\"op-1\"") && texte.contains("\"version_base\":3") && texte.contains("\"confirme_non_pointes\":true"))
        val r = Json { ignoreUnknownKeys = true }.decodeFromString(
            ReponseLotAppel.serializer(),
            """{"resultats":[{"operation_id":"op-1","resultat":"appliquee","raison_code":null,"rejouee":false},
                {"operation_id":"op-2","resultat":"conflit","raison_code":"ligne_modifiee","rejouee":false}],"valide":true}""",
        )
        val bilan = j.appliquerReponse("a1", r)
        assertEquals(BilanLot(2, 1, 0, true), bilan)
        assertEquals("2 gestes envoyés : appel validé, 1 à trancher par la vie scolaire.", AppelHorsLigne.libelleBilan(bilan))
        assertEquals(0, j.nbEnAttente())
        assertEquals(emptyList(), j.appelsEnAttente())
    }

    @Test
    fun une_reponse_partielle_garde_le_reste_et_la_persistance_est_fidele() {
        val j = journal()
        j.noter("a1", "e1", "absent", 1)
        j.noter("a1", "e2", "absent", 1)
        j.appliquerReponse("a1", ReponseLotAppel(listOf(ResultatOperationAppel("op-1", "refusee", "trop_ancienne"))))
        assertEquals(listOf("op-2"), j.enAttente("a1").map { it.operationId })
        val copie = journal()
        copie.importer(j.exporter())
        assertEquals(j.enAttente("a1"), copie.enAttente("a1"))
        copie.toutEffacer()
        assertEquals(0, copie.nbEnAttente())
        assertEquals("1 geste envoyé : 1 refusé.", AppelHorsLigne.libelleBilan(BilanLot(1, 0, 1, false)))
    }
}

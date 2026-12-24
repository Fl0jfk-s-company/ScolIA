package fr.scolia.mobile.core

import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import kotlin.test.Test
import kotlin.test.assertEquals

class BtsTest {
    @Test
    fun `lit la reponse du serveur et met en forme`() {
        val json = """[{"candidat_id":"c","eleve_id":"e","specialite":"SIO","session":2027,"voie":"scolaire","forme":"globale",
            "modes":[{"epreuve_code":"E1","libelle":"Culture","coefficient_centiemes":200,"mode":"ccf"}],
            "ccf_a_venir":[{"libelle":"Situation 1","prevue_le":"2027-03-10T13:00:00Z"}],"benefices":[],"credits":[],"total_credits":14,
            "attestations":[{"id":"a","referentiel_id":"r","total_credits":14,"delivree_le":"2027-06-30T10:00:00Z","remplacee":false}],"stages":[]}]"""
        val d = Json { ignoreUnknownKeys = true }.decodeFromString(ListSerializer(DossierBts.serializer()), json).single()
        assertEquals("SIO · session 2027", MonBts.titre(d))
        assertEquals("Contrôle en cours de formation", MonBts.libelleMode(d.modes[0].mode))
        assertEquals("Crédits : 14 / 120", MonBts.libelleCredits(d.totalCredits))
        assertEquals("30 juin 2027", MonBts.jour(d.attestations[0].delivreeLe))
        assertEquals("2,00", MonBts.centiemes(d.modes[0].coefficientCentiemes))
    }
}

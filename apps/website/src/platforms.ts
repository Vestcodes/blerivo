export interface Platform {
  name: string;
  foundIn: string;
  syncs: string[];
  streams: string[];
  note?: string;
}

const iosCannotReadAddress = 'needs the watch’s Bluetooth address, which iOS cannot read';

export const platforms: Platform[] = [
  {
    name: 'Moyoung V2',
    foundIn: 'many Fire-Boltt, Noise, Boult and Zebronics watches',
    syncs: ['Sleep', 'Steps', 'Distance', 'Active energy', 'Heart rate', 'SpO2', 'Blood pressure', 'Stress', 'Heart-rate variability', 'Respiratory rate', 'Skin temperature', 'Stored ECG'],
    streams: ['Heart rate', 'SpO2', 'Blood pressure', 'Stress', 'Heart-rate variability', 'Skin temperature', 'ECG', 'Steps', 'Distance', 'Active energy'],
  },
  {
    name: 'KaHa',
    foundIn: 'many boAt watches',
    syncs: ['Steps', 'Distance', 'Active energy', 'Sleep', 'Heart rate', 'Blood pressure', 'Skin temperature', 'SpO2', 'Stress', 'Heart-rate variability'],
    streams: ['Heart rate', 'Blood pressure', 'Skin temperature'],
  },
  {
    name: 'SMA',
    foundIn: 'boAt Wave, Lunar, Ultima and other lines',
    syncs: ['Steps', 'Distance', 'Active energy', 'Sleep', 'Heart rate', 'Blood pressure', 'Temperature', 'SpO2', 'Stress', 'Heart rate variability'],
    streams: ['Heart rate'],
  },
  {
    name: 'ZH NavPlus',
    foundIn: 'many older Noise watches',
    syncs: ['Steps', 'Sleep', 'Heart rate', 'SpO2', 'Stress', 'Temperature', 'Blood pressure', 'Distance, from workouts', 'Active energy, from workouts'],
    streams: ['Heart rate'],
  },
  {
    name: 'QC ring',
    foundIn: 'the boAt Smart Ring Active and other QRing rings',
    syncs: ['Steps', 'Distance', 'Active energy', 'Sleep', 'Heart rate', 'Temperature', 'SpO2', 'Stress', 'Heart-rate variability'],
    streams: ['Heart rate', 'SpO2', 'Stress', 'Steps', 'Distance', 'Active energy'],
  },
  {
    name: 'RT-Thread',
    foundIn: 'some Noise watches built on RT-Thread PersimWear',
    syncs: ['Steps', 'Distance', 'Active energy', 'Heart rate', 'Resting heart rate', 'SpO2', 'Stress', 'Sleep'],
    streams: ['Heart rate', 'SpO2', 'Stress'],
  },
  {
    name: 'EastApex',
    foundIn: 'boAt Leap Call, Storm Call, Wave Call and others',
    syncs: ['Sleep', 'Steps', 'Distance', 'Active energy', 'Heart rate', 'Resting heart rate', 'SpO2', 'Stress'],
    streams: ['Heart rate', 'SpO2', 'Stress'],
    note: `Binding a new watch ${iosCannotReadAddress}.`,
  },
  {
    name: 'IDO V3',
    foundIn: 'Noise ColorFit Pro watches, NoiseFit Assist and boAt ProGear',
    syncs: ['SpO2', 'Stress', 'Sleep', 'Steps', 'Distance', 'Active energy', 'Skin temperature', 'Blood pressure', 'Respiratory rate', 'Heart rate variability', 'Heart rate', 'Resting heart rate'],
    streams: ['Heart rate', 'Steps'],
  },
  {
    name: 'TouchGui',
    foundIn: 'Noise Evolve 2, ColorFit Pulse 2 and similar Noise watches',
    syncs: ['Steps', 'Distance', 'Active energy', 'Heart rate', 'Resting heart rate', 'Sleep', 'SpO2', 'Stress'],
    streams: ['Heart rate', 'Steps'],
  },
  {
    name: 'FitCloud',
    foundIn: 'some Noise, boAt and Boult watches',
    syncs: ['Heart rate', 'SpO2', 'Blood pressure', 'Skin temperature', 'Steps', 'Distance', 'Active energy', 'Respiratory rate', 'Stress', 'Sleep', 'Stored ECG'],
    streams: ['Heart rate', 'SpO2', 'Blood pressure', 'Skin temperature', 'Stress', 'ECG'],
    note: `The session ${iosCannotReadAddress}.`,
  },
  {
    name: 'Wiiteer',
    foundIn: 'Fire-Boltt watches paired with the Fire-Boltt Fit app',
    syncs: ['Steps', 'Distance', 'Active energy', 'Heart rate', 'Sleep', 'SpO2'],
    streams: ['Heart rate', 'Steps', 'Distance', 'Active energy'],
  },
  {
    name: 'YC/UTE',
    foundIn: 'boAt GloryFit and Crossbeats SmartFit watches',
    syncs: ['Steps', 'Distance', 'Active energy', 'Sleep', 'Heart rate', 'Resting heart rate', 'SpO2', 'Stress'],
    streams: ['Heart rate', 'Steps', 'Distance', 'Active energy'],
  },
  {
    name: 'J-Style 1860',
    foundIn: 'the boAt Wanderer',
    syncs: ['Steps', 'Distance', 'Active energy', 'Sleep', 'Spot heart rate', 'SpO2', 'Stress', 'Heart-rate variability', 'Blood pressure'],
    streams: ['Heart rate'],
  },
  {
    name: 'ZH Berry',
    foundIn: 'ZH Berry watches and rings',
    syncs: ['Steps', 'Distance', 'Active energy', 'Sleep', 'Respiratory rate', 'Heart rate', 'Resting heart rate', 'SpO2', 'Stress', 'Spot SpO2'],
    streams: ['Steps', 'ECG'],
    note: 'Watches are Android only, over classic Bluetooth; rings use BLE.',
  },
  {
    name: 'ZH Apricot',
    foundIn: 'many Noise watches',
    syncs: ['Steps', 'Distance', 'Active energy', 'Sleep', 'Heart rate', 'Resting heart rate', 'SpO2', 'Stress', 'Temperature', 'Respiratory rate', 'Spot heart rate', 'Spot SpO2', 'Spot stress', 'Stored ECG'],
    streams: ['Heart rate', 'Steps', 'ECG'],
  },
  {
    name: 'Noise_Wear',
    foundIn: 'watches on Noise’s own protocol',
    syncs: ['Steps', 'Distance', 'Energy burned (kind not stated)', 'Heart rate', 'Resting heart rate', 'SpO2', 'Stress', 'Skin temperature', 'Sleep'],
    streams: ['Heart rate', 'SpO2', 'Stress'],
  },
  {
    name: 'Ryeex',
    foundIn: 'some Noise watches built on Ryeex Wear',
    syncs: ['Steps', 'Distance', 'Energy burned (kind not stated)', 'Heart rate', 'Resting heart rate', 'SpO2', 'Stress', 'Skin temperature', 'Sleep'],
    streams: ['Heart rate'],
    note: `A first bind ${iosCannotReadAddress}.`,
  },
  {
    name: 'Appscomm',
    foundIn: 'Noise’s Hybrid, ColorFit Nav and ColorFit Vision watches',
    syncs: ['Steps', 'Distance', 'Active energy', 'Sleep', 'Heart rate', 'SpO2', 'Stress'],
    streams: ['Heart rate'],
  },
  {
    name: 'Creek',
    foundIn: 'some newer Noise watches',
    syncs: ['Heart rate', 'Resting heart rate', 'Stress', 'SpO2', 'Sleep', 'Steps', 'Distance', 'Active energy', 'HRV', 'Respiratory rate', 'Skin temperature', 'Blood pressure'],
    streams: ['Heart rate'],
  },
];
